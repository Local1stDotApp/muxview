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
}

/// What a session's screen says it runs, next to its log.
///
/// Codex logs each change as it is made, from its first message on; its
/// screen speaks before that. Claude Code logs the model and
/// effort picked in its `/model` and `/effort`, but its mode only once a
/// turn, and the effort it starts at, or a new model comes with, only with
/// its next answer: until the log has newer, its screen's word holds. Grok
/// Build and the Antigravity CLI show on their screens all they run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentScreenRuns {
    /// Claude Code's mode, and the one its log named then.
    mode: Option<(String, Option<String>)>,
    /// Claude Code's effort, and when its log had last named one then.
    effort: Option<(String, Option<i64>)>,
    /// Codex's footer.
    footer: Option<CodexScreensFooter>,
    /// All that a Grok Build or an Antigravity CLI runs.
    look: Option<AgentLiveLook>,
    /// The Antigravity CLI's footer named no mode when last read.
    unnamed: bool,
}

impl AgentScreenRuns {
    /// Takes what the screen of a `kind` says it runs; `run` is its log's
    /// word at the time. False when it is to be read again: it doesn't say,
    /// with a menu or a dialog in the box's place, or isn't sure yet.
    pub fn read(
        &mut self,
        kind: AgentKind,
        screen: &str,
        working: bool,
        run: &SessionTranscriptRun,
    ) -> bool {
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
        self.effort = Some((effort.to_string(), run.effort_at_millis));
    }

    /// Lets go of what the log, read since, names newer.
    pub fn settle(&mut self, run: &SessionTranscriptRun) {
        self.mode
            .take_if(|(_, logged)| *logged != run.permission_mode);
        self.effort
            .take_if(|(_, logged)| *logged != run.effort_at_millis);
    }

    /// What the session runs, by its screen and its log.
    pub fn shown(&self, kind: AgentKind, run: &SessionTranscriptRun) -> AgentRuns {
        if let Some(look) = &self.look {
            return AgentRuns {
                mode: Some(look.mode.clone()),
                model: Some(look.model.clone()),
                alias: None,
                effort: look.effort.clone(),
                plan: false,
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
            };
        }
        let model = run.picked_model.as_ref().or(run.model.as_ref());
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
                Some((effort, _)) => Some(effort.clone()),
                None => run.effort.clone(),
            },
            plan: run.plan,
        }
    }
}
