use crate::prelude::*;

/// What a line of Claude Code's `/model` or `/effort` says was set: "Set model
/// to `Opus 5.5` for this session only with `high` effort", "Set effort level
/// to max (this session only): … · Ultracode on". Set while the session rests,
/// the line is in the log; set during a turn, it is nowhere but over the input
/// box, for some seconds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ClaudePick {
    /// The model as Claude Code names it ("Opus 5.5").
    pub model: Option<String>,
    /// The effort; `Some(None)` for "auto", the model's own default, which
    /// shows with its next answer.
    pub effort: Option<Option<String>>,
    pub ultracode: Option<bool>,
}

impl ClaudePick {
    /// A line of the log, which has the names in backticks. None when it says
    /// nothing of a pick.
    pub fn logged(line: &str) -> Option<ClaudePick> {
        Self::read(line, |said| {
            let (name, rest) = said.strip_prefix('`')?.split_once('`')?;
            let effort = rest
                .split_once(" with `")
                .and_then(|(_, effort)| effort.split_once("` effort"));
            Some((name, effort.map(|(effort, _)| effort)))
        })
    }

    /// The line over the box, which has the names plain and ends in "…" where
    /// the terminal is too narrow for it.
    pub fn shown(line: &str) -> Option<ClaudePick> {
        Self::read(line, |said| {
            let after = [" for ", " and ", " with ", " · "].iter();
            let name = match after.filter_map(|words| said.find(words)).min() {
                Some(end) => &said[..end],
                // Cut inside the name.
                None if said.ends_with('…') => return None,
                None => said,
            };
            let effort = said
                .split_once(" with ")
                .and_then(|(_, effort)| effort.split_once(" effort"));
            Some((name, effort.map(|(effort, _)| effort)))
        })
    }

    /// `named`: the model's name and the effort set with it, from what follows
    /// "Set model to ".
    fn read(
        line: &str,
        named: impl Fn(&str) -> Option<(&str, Option<&str>)>,
    ) -> Option<ClaudePick> {
        type Rules = ClaudeTranscriptRules;
        let after = |prefixes: &[&str], text: &str| {
            let found = prefixes.iter().find(|prefix| text.starts_with(**prefix))?;
            Some(text[found.len()..].to_string())
        };
        let level = |word: &str| {
            let known = AgentStartOptions::EFFORTS.contains(&word);
            known.then(|| word.to_string())
        };
        let model = after(Rules::MODEL_OUTPUTS, line);
        let effort = after(Rules::EFFORT_OUTPUTS, line);
        if model.is_none() && effort.is_none() {
            after(Rules::ULTRACODE_OUTPUTS, line)?;
        }
        let mut pick = ClaudePick::default();
        if let Some((name, effort)) = model.as_deref().and_then(named) {
            pick.model = Some(name.strip_suffix(" (default)").unwrap_or(name).to_string());
            // Named only when it was changed along with the model.
            pick.effort = effort.and_then(level).map(Some);
        } else if let Some(said) = effort {
            // "Effort level: auto (currently medium)" sets nothing: it says
            // what auto comes to.
            let said = said.strip_prefix("auto (currently ").unwrap_or(&said);
            let word = said.split([' ', ':', ')']).next().unwrap_or("");
            pick.effort = match level(word) {
                None if word != "auto" => None,
                level => Some(level),
            };
        }
        // "Ultracode on (this session only): …" on its own, or behind what
        // was set with it: "… · Ultracode off for this model".
        let state = line
            .split(" · ")
            .find_map(|part| after(Rules::ULTRACODE_OUTPUTS, part));
        pick.ultracode = match state.as_deref().and_then(|it| it.split([' ', '.']).next()) {
            Some("on") => Some(true),
            Some("off") => Some(false),
            _ => None,
        };
        (pick != ClaudePick::default()).then_some(pick)
    }
}
