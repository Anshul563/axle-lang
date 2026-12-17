use std::fmt;

/// A semantic version of the form `major.minor.patch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split('.').collect();
        if parts.len() != 3 {
            return Err(format!(
                "invalid semantic version `{text}` (expected major.minor.patch)"
            ));
        }
        Ok(Self {
            major: parse_component(parts[0], text)?,
            minor: parse_component(parts[1], text)?,
            patch: parse_component(parts[2], text)?,
        })
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

fn parse_component(component: &str, version: &str) -> Result<u64, String> {
    if component.is_empty() || !component.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "invalid semantic version `{version}` (expected major.minor.patch)"
        ));
    }
    component
        .parse::<u64>()
        .map_err(|_| format!("semantic version component out of range in `{version}`"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PartialVersion {
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
    has_wildcard: bool,
}

impl PartialVersion {
    fn parse(text: &str) -> Result<Self, String> {
        if text.is_empty() {
            return Err("missing version".to_owned());
        }
        let parts: Vec<&str> = text.split('.').collect();
        if parts.len() > 3 {
            return Err(format!(
                "invalid version `{text}` (expected up to major.minor.patch)"
            ));
        }
        let mut values = [None, None, None];
        let mut has_wildcard = false;
        for (index, part) in parts.iter().enumerate() {
            if matches!(*part, "*" | "x" | "X") {
                has_wildcard = true;
                continue;
            }
            if has_wildcard {
                return Err(format!(
                    "invalid version `{text}` (wildcards must be trailing components)"
                ));
            }
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(format!("invalid version component `{part}`"));
            }
            values[index] = Some(part.parse::<u64>().map_err(|_| {
                format!("version component out of range in `{text}`")
            })?);
        }
        Ok(Self {
            major: values[0],
            minor: values[1],
            patch: values[2],
            has_wildcard,
        })
    }

    fn lower(self) -> Option<SemVer> {
        self.major
            .map(|major| SemVer::new(major, self.minor.unwrap_or(0), self.patch.unwrap_or(0)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompareOp {
    Equal,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Comparator {
    op: CompareOp,
    version: SemVer,
}

/// A comma-separated set of semantic version comparators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionConstraint {
    raw: String,
    comparators: Vec<Comparator>,
}

impl VersionConstraint {
    pub fn parse(text: &str) -> Result<Self, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("version constraint cannot be empty".to_owned());
        }
        let mut comparators = Vec::new();
        for part in trimmed.split(',') {
            let part = part.trim();
            if part.is_empty() {
                return Err(format!(
                    "invalid version constraint `{text}`: empty comparator"
                ));
            }
            parse_comparator(part, &mut comparators)
                .map_err(|message| format!("invalid version constraint `{text}`: {message}"))?;
        }
        Ok(Self {
            raw: trimmed.to_owned(),
            comparators,
        })
    }

    pub fn matches(&self, version: SemVer) -> bool {
        self.comparators.iter().all(|comparator| {
            let ordering = version.cmp(&comparator.version);
            match comparator.op {
                CompareOp::Equal => ordering.is_eq(),
                CompareOp::Less => ordering.is_lt(),
                CompareOp::LessOrEqual => ordering.is_le(),
                CompareOp::Greater => ordering.is_gt(),
                CompareOp::GreaterOrEqual => ordering.is_ge(),
            }
        })
    }
}

impl fmt::Display for VersionConstraint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.raw)
    }
}

fn parse_comparator(part: &str, comparators: &mut Vec<Comparator>) -> Result<(), String> {
    let (operator, rest) = if let Some(rest) = part.strip_prefix(">=") {
        (Some(">="), rest)
    } else if let Some(rest) = part.strip_prefix("<=") {
        (Some("<="), rest)
    } else if let Some(rest) = part.strip_prefix('>') {
        (Some(">"), rest)
    } else if let Some(rest) = part.strip_prefix('<') {
        (Some("<"), rest)
    } else if let Some(rest) = part.strip_prefix('=') {
        (Some("="), rest)
    } else if let Some(rest) = part.strip_prefix('^') {
        (Some("^"), rest)
    } else if let Some(rest) = part.strip_prefix('~') {
        (Some("~"), rest)
    } else {
        (None, part)
    };
    let rest = rest.trim();
    if rest.is_empty() {
        return Err("missing version".to_owned());
    }
    if matches!(rest, "*" | "x" | "X") {
        if operator.is_some() {
            return Err("wildcards cannot be combined with an operator".to_owned());
        }
        return Ok(());
    }
    let partial = PartialVersion::parse(rest)?;
    if operator.is_some() && partial.has_wildcard {
        return Err("wildcards cannot be combined with an operator".to_owned());
    }
    let Some(lower) = partial.lower() else {
        if operator.is_some() {
            return Err("missing version".to_owned());
        }
        return Ok(());
    };
    if operator.is_none() && partial.has_wildcard {
        let upper = if let Some(minor) = partial.minor {
            SemVer::new(lower.major, increment(minor)?, 0)
        } else {
            SemVer::new(increment(lower.major)?, 0, 0)
        };
        comparators.push(Comparator {
            op: CompareOp::GreaterOrEqual,
            version: lower,
        });
        comparators.push(Comparator {
            op: CompareOp::Less,
            version: upper,
        });
        return Ok(());
    }

    match operator {
        None | Some("^") => {
            let upper = caret_upper_bound(partial)?;
            comparators.push(Comparator {
                op: CompareOp::GreaterOrEqual,
                version: lower,
            });
            comparators.push(Comparator {
                op: CompareOp::Less,
                version: upper,
            });
        }
        Some("~") => {
            let upper = tilde_upper_bound(partial)?;
            comparators.push(Comparator {
                op: CompareOp::GreaterOrEqual,
                version: lower,
            });
            comparators.push(Comparator {
                op: CompareOp::Less,
                version: upper,
            });
        }
        Some("=") => {
            if partial.patch.is_some() {
                comparators.push(Comparator {
                    op: CompareOp::Equal,
                    version: lower,
                });
            } else if let Some(minor) = partial.minor {
                comparators.push(Comparator {
                    op: CompareOp::GreaterOrEqual,
                    version: lower,
                });
                comparators.push(Comparator {
                    op: CompareOp::Less,
                    version: SemVer::new(lower.major, increment(minor)?, 0),
                });
            } else {
                comparators.push(Comparator {
                    op: CompareOp::GreaterOrEqual,
                    version: lower,
                });
                comparators.push(Comparator {
                    op: CompareOp::Less,
                    version: SemVer::new(increment(lower.major)?, 0, 0),
                });
            }
        }
        Some(">=") => comparators.push(Comparator {
            op: CompareOp::GreaterOrEqual,
            version: lower,
        }),
        Some(">") => comparators.push(Comparator {
            op: CompareOp::Greater,
            version: lower,
        }),
        Some("<=") => comparators.push(Comparator {
            op: CompareOp::LessOrEqual,
            version: lower,
        }),
        Some("<") => comparators.push(Comparator {
            op: CompareOp::Less,
            version: lower,
        }),
        Some(other) => return Err(format!("unsupported operator `{other}`")),
    }
    Ok(())
}

fn caret_upper_bound(partial: PartialVersion) -> Result<SemVer, String> {
    let major = partial
        .major
        .ok_or_else(|| "missing major version".to_owned())?;
    if major > 0 {
        return Ok(SemVer::new(increment(major)?, 0, 0));
    }
    match (partial.minor, partial.patch) {
        (None, _) => Ok(SemVer::new(1, 0, 0)),
        (Some(minor), _) if minor > 0 => Ok(SemVer::new(0, increment(minor)?, 0)),
        (Some(_), None) => Ok(SemVer::new(0, 1, 0)),
        (Some(_), Some(patch)) if patch > 0 => Ok(SemVer::new(0, 0, increment(patch)?)),
        (Some(_), Some(_)) => Ok(SemVer::new(0, 0, 1)),
    }
}

fn tilde_upper_bound(partial: PartialVersion) -> Result<SemVer, String> {
    let major = partial
        .major
        .ok_or_else(|| "missing major version".to_owned())?;
    if let Some(minor) = partial.minor {
        Ok(SemVer::new(major, increment(minor)?, 0))
    } else {
        Ok(SemVer::new(increment(major)?, 0, 0))
    }
}

fn increment(value: u64) -> Result<u64, String> {
    value
        .checked_add(1)
        .ok_or_else(|| "version component overflow".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(constraint: &str, version: &str) -> bool {
        VersionConstraint::parse(constraint)
            .expect("constraint should parse")
            .matches(SemVer::parse(version).expect("version should parse"))
    }

    #[test]
    fn parses_and_orders_versions() {
        assert_eq!(
            SemVer::parse("1.2.3").expect("valid version"),
            SemVer::new(1, 2, 3)
        );
        assert!(SemVer::parse("1.2.3") < SemVer::parse("1.10.0"));
        assert!(SemVer::parse("1.2").is_err());
        assert!(SemVer::parse("1.2.x").is_err());
    }

    #[test]
    fn matches_caret_constraints() {
        assert!(matches("^1.2.3", "1.2.3"));
        assert!(matches("^1.2.3", "1.9.0"));
        assert!(!matches("^1.2.3", "2.0.0"));
        assert!(matches("^0.2.3", "0.2.9"));
        assert!(!matches("^0.2.3", "0.3.0"));
        assert!(matches("^0.0.3", "0.0.3"));
        assert!(!matches("^0.0.3", "0.0.4"));
        assert!(matches("^0.0", "0.0.9"));
        assert!(!matches("^0.0", "0.1.0"));
        assert!(matches("^0", "0.9.9"));
        assert!(!matches("^0", "1.0.0"));
        assert!(matches("1.2.3", "1.4.0"));
        assert!(!matches("1.2.3", "2.0.0"));
    }

    #[test]
    fn matches_tilde_and_comparison_constraints() {
        assert!(matches("~1.2.3", "1.2.9"));
        assert!(!matches("~1.2.3", "1.3.0"));
        assert!(matches("~1", "1.9.0"));
        assert!(!matches("~1", "2.0.0"));
        assert!(matches(">=1.2.0, <2.0.0", "1.5.0"));
        assert!(!matches(">=1.2.0, <2.0.0", "2.0.0"));
        assert!(matches("=1.2.3", "1.2.3"));
        assert!(!matches("=1.2.3", "1.2.4"));
        assert!(matches("=1.2", "1.2.9"));
        assert!(!matches("=1.2", "1.3.0"));
    }

    #[test]
    fn matches_wildcards_and_rejects_invalid_constraints() {
        assert!(matches("*", "99.0.0"));
        assert!(matches("1.2.*", "1.2.7"));
        assert!(!matches("1.2.*", "1.3.0"));
        assert!(VersionConstraint::parse("").is_err());
        assert!(VersionConstraint::parse(">=1.2.0,").is_err());
        assert!(VersionConstraint::parse("^1.2.*").is_err());
        assert!(VersionConstraint::parse(">=nope").is_err());
    }
}
