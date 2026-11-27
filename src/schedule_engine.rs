//! Planificador determinista de eventos dentro de los 1800 s del ciclo.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventState {
    Pending,
    Active,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    Start(u32),
    Update(u32),
    End(u32),
}

#[derive(Clone, Debug)]
pub struct ScheduledEvent {
    pub id: u32,
    pub title: &'static str,
    pub start_sec: f32,
    pub end_sec: f32,
    pub state: EventState,
    pub required_clue: Option<&'static str>,
}

impl ScheduledEvent {
    pub fn new(
        id: u32,
        title: &'static str,
        start_sec: f32,
        end_sec: f32,
        required_clue: Option<&'static str>,
    ) -> Self {
        assert!(end_sec > start_sec, "el evento debe tener duración positiva");
        Self {
            id,
            title,
            start_sec,
            end_sec,
            state: EventState::Pending,
            required_clue,
        }
    }
}

pub struct ScheduleEngine {
    events: Vec<ScheduledEvent>,
}

impl Default for ScheduleEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ScheduleEngine {
    pub fn new() -> Self {
        Self {
            events: Vec::new(),
        }
    }

    pub fn add(&mut self, event: ScheduledEvent) {
        self.events.push(event);
    }

    /// Devuelve las transiciones ocurridas en este frame. Un evento se inicia
    /// una sola vez, se actualiza mientras está activo y se cierra limpiamente
    /// al llegar a `end_sec` (o al expirar el ciclo).
    pub fn tick(&mut self, now: f32, expired: bool) -> Vec<Transition> {
        let mut out = Vec::new();
        for ev in &mut self.events {
            if ev.state == EventState::Completed {
                continue;
            }
            match ev.state {
                EventState::Pending if now >= ev.start_sec => {
                    ev.state = EventState::Active;
                    out.push(Transition::Start(ev.id));
                    if !expired && now < ev.end_sec {
                        out.push(Transition::Update(ev.id));
                    }
                }
                EventState::Active => {
                    if expired || now >= ev.end_sec {
                        ev.state = EventState::Completed;
                        out.push(Transition::End(ev.id));
                    } else {
                        out.push(Transition::Update(ev.id));
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Cierre forzado de todos los eventos activos (reinicio del ciclo).
    pub fn finish_all(&mut self) -> Vec<Transition> {
        let mut out = Vec::new();
        for ev in &mut self.events {
            if ev.state == EventState::Active {
                ev.state = EventState::Completed;
                out.push(Transition::End(ev.id));
            }
        }
        out
    }

    /// Prepara el planificador para el ciclo siguiente.
    pub fn reset(&mut self) {
        for ev in &mut self.events {
            ev.state = EventState::Pending;
        }
    }

    pub fn seek(&mut self, now: f32) {
        for ev in &mut self.events {
            ev.state = if now < ev.start_sec {
                EventState::Pending
            } else if now < ev.end_sec {
                EventState::Active
            } else {
                EventState::Completed
            };
        }
    }

    pub fn state(&self, id: u32) -> EventState {
        self.events
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.state)
            .unwrap_or(EventState::Completed)
    }

    pub fn event(&self, id: u32) -> Option<&ScheduledEvent> {
        self.events.iter().find(|e| e.id == id)
    }

    pub fn events(&self) -> &[ScheduledEvent] {
        &self.events
    }

    pub fn active_count(&self) -> usize {
        self.events
            .iter()
            .filter(|e| e.state == EventState::Active)
            .count()
    }
}
