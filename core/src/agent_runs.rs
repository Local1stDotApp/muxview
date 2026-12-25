use crate::prelude::*;

/// What a session runs, as every client shows it: under its title, and
/// checked in the menus that switch it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AgentRuns {
    /// Its permission mode by `--permission-mode`'s names, or the preset of
    /// Codex's `/permissions`.
    pub mode: Option<String>,
    /// Its model, as the agent names it: "Opus 5.5", "GPT-6-Luna".
    pub model: Option<String>,
    /// The model as Claude Code's `/model` lists it (`opus`).
    pub alias: Option<String>,
    /// `low` … `max`; None when it isn't known, or the agent keeps to its
    /// default.
    pub effort: Option<String>,
    /// Codex is in Plan mode.
    pub plan: bool,
    /// Claude Code's Ultracode is on: a workflow on every task, whatever the
    /// effort.
    pub ultracode: bool,
}

/// What a session's screen says it runs, next to its log.
///
/// Codex logs each change as it is made, from its first message on; its
/// screen speaks before that. Claude Code logs the model and
/// effort picked in its `/model` and `/effort` while it rests, but not those
/// picked during a turn; its mode only once a turn; and the effort it starts
/// at, or a new model comes with, only with its next answer: until the log has
/// newer, its screen's word holds. So it does for Ultracode, which ends with
/// the process while the log's last word is still that it is on. Grok Build
/// and the Antigravity CLI show on their screens all they run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentScreenRuns {
    /// Claude Code's mode, and the one its log named then.
    mode: Option<(String, Option<String>)>,
    /// Claude Code's model, picked during a turn.
    model: Option<Picked>,
    /// Claude Code's effort.
    effort: Option<Picked>,
    /// Whether Ultracode is on, and when the log had last said so then.
    ultracode: Option<(bool, Option<i64>)>,
    /// Codex's footer.
    footer: Option<CodexScreensFooter>,
    /// All that a Grok Build or an Antigravity CLI runs.
    look: Option<AgentLiveLook>,
    /// The Antigravity CLI's footer named no mode when last read.
    unnamed: bool,
}

/// A model or an effort of Claude Code's that its log doesn't name yet.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Picked {
    name: String,
    /// When the log had last named one then.
    logged_at: Option<i64>,
    /// The turn under way then, or the last one: when its message was typed.
    turn_at: Option<i64>,
}

impl Picked {
    /// Holds `name`, picked just now, or since it was first seen: a screen
    /// says it for some seconds, over several looks.
    fn hold(
        held: &mut Option<Picked>,
        name: &str,
        said: SessionTranscriptSaid,
        run: &SessionTranscriptRun,
    ) {
        if held.as_ref().is_none_or(|held| held.name != name) {
            *held = Some(Picked {
                name: name.to_string(),
                logged_at: said.at_millis,
                turn_at: run.prompt_at_millis,
            });
        }
    }

    /// Lets go of it once the log names a newer one: `named` is the one it
    /// names now. The answers of the turn it was picked in may still name the
    /// one before.
    fn settle(held: &mut Option<Picked>, said: SessionTranscriptSaid, named: Option<&str>) {
        held.take_if(|held| {
            held.logged_at != said.at_millis
                && (held.turn_at != said.turn_at_millis || named == Some(held.name.as_str()))
        });
    }
}

impl AgentScreenRuns {
    /// Takes what the screen of a `kind` says it runs, read with its colours
    /// where it has them; `run` is its log's word at the time. False when it is
    /// to be read again: it doesn't say, with a menu or a dialog in the box's
    /// place, or isn't sure yet.
    pub fn read(
        &mut self,
        kind: AgentKind,
        screen: &str,
        working: bool,
        run: &SessionTranscriptRun,
    ) -> bool {
        let coloured = screen;
        let screen = &ClaudeInputBox::plain_text(coloured);
        match kind {
            AgentKind::Claude => {
                // A footer that names no mode is Manual, as older versions
                // draw it; under a Claude Code at work it may only be out of
                // sight, as while a command is typed.
                let mode = if working {
                    ClaudeScreens::permission_mode(screen)
                } else {
                    ClaudeLiveSettings::read(screen).map(|read| read.mode)
                };
                // The effort shows until an answer has run at it.
                if let Some(effort) = ClaudeScreens::effort_indicator(screen) {
                    self.picked(&effort, run);
                }
                if let Some(model) = ClaudeScreens::switched_model(screen) {
                    Picked::hold(&mut self.model, &model, run.model_said, run);
                }
                if let Some(on) = ClaudeScreens::ultracode(coloured) {
                    self.picked_ultracode(on, run);
                }
                let found = mode.is_some();
                if let Some(mode) = mode {
                    self.mode = Some((mode, run.permission_mode.clone()));
                }
                found
            }
            AgentKind::Codex => {
                let footer = CodexScreens::footer(screen);
                let found = footer.is_some();
                if found {
                    self.footer = footer;
                }
                found
            }
            AgentKind::Grok | AgentKind::Agy => {
                let Some(look) = AgentLive::look(kind, screen) else {
                    return false;
                };
                // The Antigravity CLI's footer names no mode in its default
                // one, nor for about a second after a turn in any other: it
                // counts once a second read agrees.
                let unnamed = kind == AgentKind::Agy && look.mode == "default";
                let sure = !unnamed || std::mem::replace(&mut self.unnamed, true);
                self.unnamed = unnamed;
                if sure || self.look.is_none() {
                    self.look = Some(look);
                }
                sure
            }
        }
    }

    /// What Claude Code's `/model` said the model just picked there runs at.
    pub fn picked(&mut self, effort: &str, run: &SessionTranscriptRun) {
        Picked::hold(&mut self.effort, effort, run.effort_said, run);
    }

    /// Whether the screen, or a switch from here, told of Ultracode.
    pub fn knows_ultracode(&self) -> bool {
        self.ultracode.is_some()
    }

    /// Whether Claude Code's Ultracode was turned on or off.
    pub fn picked_ultracode(&mut self, on: bool, run: &SessionTranscriptRun) {
        self.ultracode = Some((on, run.ultracode_at_millis));
    }

    /// Lets go of what the log, read since, names newer.
    pub fn settle(&mut self, run: &SessionTranscriptRun) {
        self.mode
            .take_if(|(_, logged)| *logged != run.permission_mode);
        let model = run.picked_model.as_ref().or(run.model.as_ref());
        let model = model.map(|model| AgentModelName::on_screen(AgentKind::Claude, model));
        Picked::settle(&mut self.model, run.model_said, model.as_deref());
        Picked::settle(&mut self.effort, run.effort_said, run.effort.as_deref());
        self.ultracode
            .take_if(|(_, logged)| *logged != run.ultracode_at_millis);
    }

    /// The log was read further back, from where it said `before`: what it
    /// names now is older than what the screen said.
    pub fn read_earlier(&mut self, before: &SessionTranscriptRun, run: &SessionTranscriptRun) {
        if let Some((_, logged)) = &mut self.mode
            && *logged == before.permission_mode
        {
            logged.clone_from(&run.permission_mode);
        }
        for (picked, was, is) in [
            (&mut self.model, before.model_said, run.model_said),
            (&mut self.effort, before.effort_said, run.effort_said),
        ] {
            if let Some(picked) = picked
                && picked.logged_at == was.at_millis
            {
                picked.logged_at = is.at_millis;
            }
        }
        if let Some((_, logged)) = &mut self.ultracode
            && *logged == before.ultracode_at_millis
        {
            *logged = run.ultracode_at_millis;
        }
    }

    /// The model picked in Claude Code's `/model` since its last answer, as
    /// Claude Code names it.
    pub fn picked_model<'a>(&'a self, run: &'a SessionTranscriptRun) -> Option<&'a String> {
        let picked = self.model.as_ref().map(|picked| &picked.name);
        picked.or(run.picked_model.as_ref())
    }

    /// What the session runs, by its screen and its log.
    pub fn shown(&self, kind: AgentKind, run: &SessionTranscriptRun) -> AgentRuns {
        if let Some(look) = &self.look {
            return AgentRuns {
                mode: Some(look.mode.clone()),
                model: Some(look.model.clone()),
                alias: None,
                effort: look.effort.clone(),
                ..AgentRuns::default()
            };
        }
        if let Some(footer) = &self.footer
            && run.model.is_none()
        {
            return AgentRuns {
                mode: run.permission_mode.clone(),
                model: Some(footer.model.clone()),
                alias: None,
                effort: footer.effort.clone(),
                plan: footer.plan,
                ..AgentRuns::default()
            };
        }
        let model = self.picked_model(run).or(run.model.as_ref());
        let alias = model
            .filter(|_| kind == AgentKind::Claude)
            .and_then(|model| {
                let model = model.to_lowercase();
                let known = ClaudeLiveSwitch::MODELS.iter();
                known.copied().find(|alias| model.contains(alias))
            });
        // Codex's own name for the model its log gives the id of.
        let named = |id: &String| {
            let name = self.footer.as_ref().map(|footer| &footer.model);
            name.filter(|name| name.replace(' ', "-").eq_ignore_ascii_case(id))
                .cloned()
        };
        AgentRuns {
            mode: match &self.mode {
                Some((mode, _)) => Some(mode.clone()),
                None => run.permission_mode.clone(),
            },
            model: model.map(|model| {
                named(model).unwrap_or_else(|| AgentModelName::on_screen(kind, model))
            }),
            alias: alias.map(str::to_string),
            effort: match &self.effort {
                Some(picked) => Some(picked.name.clone()),
                None => run.effort.clone(),
            },
            plan: run.plan,
            ultracode: match self.ultracode {
                Some((on, _)) => on,
                None => run.ultracode.unwrap_or(false),
            },
        }
    }
}
