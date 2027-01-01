use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::VecDeque;

const BATCH_LIMIT: usize = 32;
const ITEM_BYTES: usize = 4 * 1024;

#[derive(Default)]
pub struct InspectorEvents {
    order: u64,
    network: Stream,
    console: Stream,
    lifecycle: Stream,
}

#[derive(Default)]
struct Stream {
    records: VecDeque<Event>,
    sequence: u64,
    generation: u64,
    bytes: usize,
    dropped: u64,
}

struct Event {
    order: u64,
    sequence: u64,
    bytes: usize,
    value: Value,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cursors {
    network: Option<Cursor>,
    console: Option<Cursor>,
}

#[derive(Deserialize)]
struct Cursor {
    generation: u64,
    after: u64,
}

impl InspectorEvents {
    pub fn position(&self) -> u64 {
        self.order
    }

    pub fn document_records(&self, after: u64) -> impl Iterator<Item = &Value> {
        self.network
            .records
            .iter()
            .chain(&self.console.records)
            .filter(move |record| record.order > after)
            .map(|record| &record.value)
    }

    pub fn push(&mut self, value: Value, bytes: usize) {
        let name = value["event"].as_str().unwrap_or_default();
        let (stream, capacity, budget) = if name.starts_with("Network.") {
            (&mut self.network, 256, 128 * 1024)
        } else if name.starts_with("Runtime.") {
            (&mut self.console, 128, 128 * 1024)
        } else {
            (&mut self.lifecycle, 32, 16 * 1024)
        };
        if bytes > ITEM_BYTES {
            stream.dropped += 1;
            return;
        }
        while stream.records.len() >= capacity || stream.bytes + bytes > budget {
            if let Some(oldest) = stream.records.pop_front() {
                stream.bytes -= oldest.bytes;
                stream.dropped += 1;
            }
        }
        self.order += 1;
        stream.sequence += 1;
        stream.bytes += bytes;
        stream.records.push_back(Event {
            order: self.order,
            sequence: stream.sequence,
            bytes,
            value,
        });
    }

    pub fn batch(&self, cursors: Cursors) -> Value {
        json!({"network":self.network.batch(cursors.network),"console":self.console.batch(cursors.console)})
    }

    pub fn clear(&mut self, domain: Option<&str>) -> crate::Result<()> {
        match domain {
            Some("network") => self.network.clear(),
            Some("console") => self.console.clear(),
            None => {
                self.network.clear();
                self.console.clear();
                self.lifecycle.clear();
            }
            _ => return Err("Unknown Inspector log".into()),
        }
        Ok(())
    }

    pub fn legacy_snapshot(&self) -> Value {
        let mut merged: Vec<_> = self
            .network
            .records
            .iter()
            .chain(&self.console.records)
            .chain(&self.lifecycle.records)
            .collect();
        merged.sort_unstable_by_key(|record| record.order);
        let first = merged.len().saturating_sub(384);
        json!(merged[first..]
            .iter()
            .map(|record| &record.value)
            .collect::<Vec<_>>())
    }
}

impl Stream {
    fn clear(&mut self) {
        self.generation += 1;
        self.records.clear();
        self.bytes = 0;
        self.dropped = 0;
    }

    fn batch(&self, cursor: Option<Cursor>) -> Value {
        let first = self
            .records
            .front()
            .map_or(self.sequence + 1, |record| record.sequence);
        let reset = cursor.as_ref().is_none_or(|cursor| {
            cursor.generation != self.generation || cursor.after > self.sequence
        });
        let after = if reset {
            first - 1
        } else {
            cursor.map_or(0, |cursor| cursor.after).max(first - 1)
        };
        let skip = (after + 1 - first) as usize;
        let next = self.sequence.min(after + BATCH_LIMIT as u64);
        let entries: Vec<_> = self
            .records
            .iter()
            .skip(skip)
            .take(BATCH_LIMIT)
            .map(|event| &event.value)
            .collect();
        json!({"generation":self.generation,"first":first,"next":next,"dropped":self.dropped,"reset":reset,"more":next<self.sequence,"entries":entries})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_pages_by_cursor_and_clear_is_independent() {
        let mut events = InspectorEvents::default();
        events.push(json!({"event":"Runtime.consoleAPICalled"}), 128);
        for index in 0..300 {
            events.push(
                json!({"event":"Network.loadingFinished","index":index}),
                128,
            );
        }
        let first = events.batch(Cursors::default());
        assert_eq!(first["network"]["dropped"], 44);
        assert_eq!(first["network"]["entries"].as_array().unwrap().len(), 32);
        assert_eq!(first["network"]["entries"][0]["index"], 44);
        let cursors = || Cursors {
            network: Some(Cursor {
                generation: 0,
                after: 76,
            }),
            console: Some(Cursor {
                generation: 0,
                after: 1,
            }),
        };
        assert_eq!(
            events.batch(cursors())["network"]["entries"][0]["index"],
            76
        );
        events.clear(Some("network")).unwrap();
        let clear = events.batch(cursors());
        assert_eq!(clear["network"]["reset"], true);
        assert_eq!(clear["network"]["entries"], json!([]));
        assert_eq!(clear["console"]["reset"], false);
        assert_eq!(events.legacy_snapshot().as_array().unwrap().len(), 1);
    }

    #[test]
    fn large_records_and_byte_budget_keep_memory_bounded() {
        let mut events = InspectorEvents::default();
        events.push(json!({"event":"Runtime.consoleAPICalled"}), ITEM_BYTES + 1);
        for _ in 0..33 {
            events.push(json!({"event":"Runtime.consoleAPICalled"}), ITEM_BYTES);
        }
        assert_eq!(events.console.bytes, 128 * 1024);
        assert_eq!(events.console.records.len(), 32);
        assert_eq!(events.console.dropped, 2);
    }
}
