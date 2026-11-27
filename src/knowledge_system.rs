//! Persistencia de pistas descubiertas entre ciclos.
//!
//! Todo el estado se guarda en `timeloop_save.json` junto al ejecutable.
//! El sistema es deliberadamente simple: un `HashMap` serializado por serde.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clue {
    pub title: String,
    pub description: String,
    pub discovered_at_sec: f32,
    pub cycle: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SaveData {
    #[serde(default)]
    clues: HashMap<String, Clue>,
    #[serde(default)]
    cycle: u32,
}

pub struct KnowledgeSystem {
    clues: HashMap<String, Clue>,
    cycle: u32,
    path: PathBuf,
}

impl KnowledgeSystem {
    /// Carga el archivo si existe. Un archivo corrupto se ignora (se empieza
    /// limpio) en lugar de impedir que el juego arranque.
    pub fn new(path: PathBuf) -> Self {
        let mut me = Self {
            clues: HashMap::new(),
            cycle: 1,
            path,
        };
        me.load();
        me
    }

    pub fn with_default_path() -> Self {
        Self::new(PathBuf::from("timeloop_save.json"))
    }

    fn load(&mut self) {
        let Ok(text) = fs::read_to_string(&self.path) else {
            return;
        };
        let Ok(data) = serde_json::from_str::<SaveData>(&text) else {
            return;
        };
        self.clues = data.clues;
        self.cycle = data.cycle.max(1);
    }

    pub fn save(&self) -> std::io::Result<()> {
        let data = SaveData {
            clues: self.clues.clone(),
            cycle: self.cycle,
        };
        let text = serde_json::to_string_pretty(&data)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&self.path, text)
    }

    /// Devuelve `true` cuando la pista era nueva.
    pub fn unlock(&mut self, id: &str, title: &str, desc: &str, discovered_at_sec: f32) -> bool {
        if self.clues.contains_key(id) {
            return false;
        }
        self.clues.insert(
            id.to_owned(),
            Clue {
                title: title.to_owned(),
                description: desc.to_owned(),
                discovered_at_sec,
                cycle: self.cycle,
            },
        );
        let _ = self.save();
        true
    }

    pub fn has(&self, id: &str) -> bool {
        self.clues.contains_key(id)
    }

    pub fn get(&self, id: &str) -> Option<&Clue> {
        self.clues.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Clue)> {
        self.clues.iter()
    }

    pub fn count(&self) -> usize {
        self.clues.len()
    }

    pub fn cycle(&self) -> u32 {
        self.cycle
    }

    /// Inicia un ciclo nuevo. Las pistas NO se borran: son la persistencia
    /// entre rebobinados/reinicios.
    pub fn next_cycle(&mut self) -> u32 {
        self.cycle = self.cycle.wrapping_add(1).max(1);
        let _ = self.save();
        self.cycle
    }

    /// Limpieza explícita (comando de depuración). No se llama en el reset
    /// normal del bucle temporal.
    pub fn wipe(&mut self) {
        self.clues.clear();
        self.cycle = 1;
        let _ = self.save();
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
