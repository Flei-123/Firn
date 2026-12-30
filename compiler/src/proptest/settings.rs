// SPDX-License-Identifier: MPL-2.0
//! The command line flags of property tests.

const DEFAULT_SEED: u64 = 1;
const DEFAULT_CASES: u64 = 100;

#[derive(Clone, Debug)]
pub(crate) struct Settings {
    /// `--test-contracts`: also test functions with `requires` / `ensures`
    pub contracts: bool,
    pub seed: u64,
    /// accepted inputs per property
    pub cases: u64,
    /// `--test-replay=NAME:CHOICES`: run this one input again
    pub replay: Option<(String, String)>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { contracts: false, seed: DEFAULT_SEED, cases: DEFAULT_CASES, replay: None }
    }
}

impl Settings {
    /// `Ok(false)`: not one of these flags.
    pub(crate) fn parse_flag(&mut self, arg: &str) -> Result<bool, String> {
        if arg == "--test-contracts" {
            self.contracts = true;
        } else if let Some(v) = arg.strip_prefix("--test-seed=") {
            self.seed = v.parse().map_err(|_| format!("'{arg}' is no number"))?;
        } else if let Some(v) = arg.strip_prefix("--test-cases=") {
            self.cases = v.parse().ok().filter(|n| *n > 0).ok_or_else(|| format!("'{arg}' is no positive number"))?;
        } else if let Some(v) = arg.strip_prefix("--test-replay=") {
            self.replay = Some(parse_replay(v).ok_or_else(|| format!("'{arg}' is not NAME:CHOICES, e.g. 'add:1.0.5'"))?);
        } else {
            return Ok(false);
        }
        Ok(true)
    }
}

/// The choices are spliced into a text literal of the runner, so only digits
/// and dots may pass.
fn parse_replay(value: &str) -> Option<(String, String)> {
    let (name, choices) = value.rsplit_once(':')?;
    let clean = choices.chars().all(|c| c.is_ascii_digit() || c == '.');
    (!name.is_empty() && clean).then(|| (name.to_string(), choices.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_takes_a_name_and_dotted_digits_only() {
        assert_eq!(parse_replay("add:1.0.5"), Some(("add".to_string(), "1.0.5".to_string())));
        assert_eq!(parse_replay("add:"), Some(("add".to_string(), String::new())));
        assert_eq!(parse_replay("add"), None);
        assert_eq!(parse_replay("add:1\""), None);
    }
}
