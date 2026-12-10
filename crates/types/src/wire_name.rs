//! A wire as `view.select` names it (commands.md 9.2): its name, `got -> kept`, and the arm of a `yield` that the name alone
//! does not tell apart (another arm yields the same value to the same output, or the selector reads it). In JSON, the name
//! alone is a string, and with its arm `{ "wire": "got -> kept", "arm": "voltage(v)" }`; a binary format, which tells no
//! form from another (the messages of the web page), has the pair.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A wire named, with the arm of its `yield` when the name alone is ambiguous.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WireName {
    pub wire: String,
    /// The patterns or the source of the arm, as the text writes them, as `wire.disconnect` takes its `arm`.
    pub arm: Option<String>,
}

impl WireName {
    /// A wire named alone.
    pub fn new(wire: impl Into<String>) -> WireName {
        WireName { wire: wire.into(), arm: None }
    }

    /// A wire named with its arm.
    pub fn in_arm(wire: impl Into<String>, arm: impl Into<String>) -> WireName {
        WireName { wire: wire.into(), arm: Some(arm.into()) }
    }

    /// Whether it is the wire of the notifier of an arm of an `events`, `quit -> h.source.quit`: the source that the arm
    /// writes, which `wire.connect` and `wire.disconnect` refuse (commands.md 9.2).
    pub fn is_source(&self) -> bool {
        let Some((_, to)) = self.wire.split_once("->") else { return false };
        let source = to.trim().split_once('.').and_then(|(_, input)| input.strip_prefix("source."));
        source.is_some_and(|name| !name.is_empty() && !name.contains('.') && !name.chars().all(|letter| letter.is_ascii_digit()))
    }
}

impl std::fmt::Display for WireName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.arm {
            None => formatter.write_str(&self.wire),
            Some(arm) => write!(formatter, "{} (arm `{arm}`)", self.wire),
        }
    }
}

impl Serialize for WireName {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() { Written::from(self.clone()).serialize(serializer) } else { (&self.wire, &self.arm).serialize(serializer) }
    }
}

impl<'de> Deserialize<'de> for WireName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<WireName, D::Error> {
        if deserializer.is_human_readable() {
            Written::deserialize(deserializer).map(WireName::from)
        } else {
            <(String, Option<String>)>::deserialize(deserializer).map(|(wire, arm)| WireName { wire, arm })
        }
    }
}

/// The two forms it is written in: an object has `wire`, and `arm` or none, and nothing else.
#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Written {
    Alone(String),
    InArm {
        wire: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arm: Option<String>,
    },
}

impl From<Written> for WireName {
    fn from(written: Written) -> WireName {
        match written {
            Written::Alone(wire) => WireName::new(wire),
            Written::InArm { wire, arm } => WireName { wire, arm },
        }
    }
}

impl From<WireName> for Written {
    fn from(name: WireName) -> Written {
        match name.arm {
            None => Written::Alone(name.wire),
            Some(arm) => Written::InArm { wire: name.wire, arm: Some(arm) },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::WireName;

    #[test]
    fn a_wire_is_a_name_or_an_object_with_its_arm() {
        let read = |value: serde_json::Value| serde_json::from_value::<WireName>(value).ok();
        assert_eq!(read(json!("x -> y")), Some(WireName::new("x -> y")));
        assert_eq!(read(json!({ "wire": "got -> kept", "arm": "voltage(v)" })), Some(WireName::in_arm("got -> kept", "voltage(v)")));
        assert_eq!(read(json!({ "wire": "got -> kept" })), Some(WireName::new("got -> kept")));
        assert_eq!(read(json!({ "wire": "got -> kept", "arms": "x" })), None);
        assert_eq!(read(json!(3)), None);
        let both = vec![WireName::new("a -> b"), WireName::in_arm("got -> kept", "stop")];
        let written = serde_json::to_value(&both).unwrap_or_default();
        assert_eq!(written, json!(["a -> b", { "wire": "got -> kept", "arm": "stop" }]));
        assert_eq!(serde_json::from_value::<Vec<WireName>>(written).ok(), Some(both));
    }

    #[test]
    fn the_wire_of_a_source_is_told_by_its_name() {
        assert!(WireName::new("quit -> h.source.quit").is_source());
        assert!(!WireName::new("quit -> h.quit").is_source());
        assert!(!WireName::new("x -> msg.source.2").is_source());
        assert!(!WireName::new("x -> source").is_source());
    }
}
