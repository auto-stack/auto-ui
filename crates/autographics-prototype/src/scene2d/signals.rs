//! Deterministic 2D signal bus with connection lifetime management (`PLAN-221`).

use serde::{Deserialize, Serialize};

use super::tree::NodeId;

/// Typed payload carried by a 2D scene signal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum SignalPayload {
    Empty,
    Int(i64),
    Float(f32),
    Bool(bool),
    Str(String),
    Node(NodeId),
    Vec2([f32; 2]),
}

impl Default for SignalPayload {
    fn default() -> Self {
        Self::Empty
    }
}

/// Directed connection from `(source, signal)` to `(target, handler)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalConnection {
    pub id: u64,
    pub source: NodeId,
    pub signal: String,
    pub target: NodeId,
    pub handler: String,
    #[serde(default)]
    pub one_shot: bool,
}

/// Event delivered through [`SignalBus2D`] during simulation or script playback.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DispatchedSignal {
    pub seq: u64,
    pub source: NodeId,
    pub signal: String,
    pub target: Option<NodeId>,
    pub handler: Option<String>,
    pub payload: SignalPayload,
}

/// Deterministic queue + connection table for intra-scene node decoupling.
#[derive(Clone, Debug, Default)]
pub struct SignalBus2D {
    next_conn_id: u64,
    next_seq: u64,
    connections: Vec<SignalConnection>,
    dispatched: Vec<DispatchedSignal>,
    history: Vec<DispatchedSignal>,
}

impl SignalBus2D {
    pub fn new() -> Self {
        Self::default()
    }

    /// Connect `(source, signal)` to `(target, handler)`.
    pub fn connect(
        &mut self,
        source: NodeId,
        signal: impl Into<String>,
        target: NodeId,
        handler: impl Into<String>,
        one_shot: bool,
    ) -> u64 {
        let signal_s = signal.into();
        let handler_s = handler.into();
        if let Some(existing) = self.connections.iter_mut().find(|c| {
            c.source == source
                && c.signal == signal_s
                && c.target == target
                && c.handler == handler_s
        }) {
            existing.one_shot = one_shot;
            return existing.id;
        }
        self.next_conn_id += 1;
        let id = self.next_conn_id;
        self.connections.push(SignalConnection {
            id,
            source,
            signal: signal_s,
            target,
            handler: handler_s,
            one_shot,
        });
        id
    }

    pub fn disconnect(&mut self, conn_id: u64) -> bool {
        let before = self.connections.len();
        self.connections.retain(|c| c.id != conn_id);
        self.connections.len() != before
    }

    /// Remove every connection referencing a freed node as either source or target.
    pub fn disconnect_node(&mut self, node: NodeId) -> usize {
        let before = self.connections.len();
        self.connections
            .retain(|c| c.source != node && c.target != node);
        before - self.connections.len()
    }

    pub fn connections(&self) -> &[SignalConnection] {
        &self.connections
    }

    /// Emit `signal` from `source`. Always records an observation entry even if
    /// no listener is connected yet, and fans out deterministically in connection order.
    pub fn emit(&mut self, source: NodeId, signal: impl Into<String>, payload: SignalPayload) {
        let signal_s = signal.into();
        let mut matched_indices = Vec::new();
        for (i, c) in self.connections.iter().enumerate() {
            if c.source == source && c.signal == signal_s {
                matched_indices.push(i);
            }
        }

        if matched_indices.is_empty() {
            self.next_seq += 1;
            let ev = DispatchedSignal {
                seq: self.next_seq,
                source,
                signal: signal_s,
                target: None,
                handler: None,
                payload,
            };
            self.history.push(ev.clone());
            self.dispatched.push(ev);
            return;
        }

        let mut to_remove_ids = Vec::new();
        for idx in matched_indices {
            let conn = self.connections[idx].clone();
            if conn.one_shot {
                to_remove_ids.push(conn.id);
            }
            self.next_seq += 1;
            let ev = DispatchedSignal {
                seq: self.next_seq,
                source,
                signal: signal_s.clone(),
                target: Some(conn.target),
                handler: Some(conn.handler),
                payload: payload.clone(),
            };
            self.history.push(ev.clone());
            self.dispatched.push(ev);
        }

        if !to_remove_ids.is_empty() {
            self.connections.retain(|c| !to_remove_ids.contains(&c.id));
        }
    }

    pub fn drain_dispatched(&mut self) -> Vec<DispatchedSignal> {
        std::mem::take(&mut self.dispatched)
    }

    pub fn history(&self) -> &[DispatchedSignal] {
        &self.history
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.dispatched.clear();
    }
}
