//! Project-scoped text retrieval and bounded, bidirectional graph traversal.
use super::Store;
use anyhow::{Context, Result, ensure};
use rusqlite::{Row, params};
use serde::Serialize;
use std::collections::{HashSet, VecDeque};

#[derive(Debug, Serialize, serde::Deserialize)]
pub struct Fact {
    pub id: i64,
    pub source: String,
    pub relation: String,
    pub target: String,
    pub created: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<i64>,
    pub state: String,
}
/// Invalid graph input, distinguishable from a database failure.
#[derive(Debug)]
pub struct MemoryInput(pub(crate) &'static str);
impl std::fmt::Display for MemoryInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for MemoryInput {}

const SELECT: &str =
    "SELECT f.id,f.source,f.relation,f.target,f.created,f.goal,coalesce(g.state,'usuario')
 FROM facts f LEFT JOIN goals g ON g.project=f.project AND g.id=f.goal ";
fn fact(r: &Row<'_>) -> rusqlite::Result<Fact> {
    Ok(Fact {
        id: r.get(0)?,
        source: r.get(1)?,
        relation: r.get(2)?,
        target: r.get(3)?,
        created: r.get(4)?,
        goal: r.get(5)?,
        state: r.get(6)?,
    })
}

fn search_terms(text: &str) -> Result<Vec<String>> {
    ensure!(text.len() <= 4096, MemoryInput("Consulta demasiado larga"));
    let mut seen = HashSet::new();
    let terms: Vec<_> = text
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .filter(|s| {
            !matches!(
                s.as_str(),
                "de" | "del"
                    | "el"
                    | "la"
                    | "los"
                    | "las"
                    | "en"
                    | "y"
                    | "o"
                    | "a"
                    | "con"
                    | "por"
                    | "que"
                    | "qué"
                    | "para"
                    | "un"
                    | "una"
                    | "the"
                    | "and"
                    | "of"
                    | "to"
            )
        })
        .filter(|s| seen.insert(s.clone()))
        .take(16)
        .map(|s| format!("\"{s}\""))
        .collect();
    ensure!(
        !terms.is_empty(),
        MemoryInput("Indica términos de búsqueda")
    );
    Ok(terms)
}

impl Store {
    /// Only explicit user decisions are stored here. Runtime observations come from evidence.
    pub fn remember(&mut self, source: &str, relation: &str, target: &str) -> Result<i64> {
        self.cycle_root()?;
        let (source, relation, target) = (source.trim(), relation.trim(), target.trim());
        for (s, max) in [(source, 256), (relation, 80), (target, 2048)] {
            ensure!(
                !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control),
                MemoryInput("Campo vacío, demasiado largo o con caracteres de control")
            );
        }
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO facts(project,source,relation,target) VALUES(?,?,?,?)",
            params![self.project, source, relation, target],
        )?;
        let id=tx.query_row("SELECT id FROM facts WHERE project=? AND goal IS NULL AND source=? AND relation=? AND target=?",params![self.project,source,relation,target],|r|r.get(0))?;
        tx.execute(
            "UPDATE facts SET independent=1,pending=0 WHERE project=? AND id=?",
            params![self.project, id],
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn forget(&self, id: i64) -> Result<()> {
        self.cycle_root()?;
        ensure!(
            self.db.execute(
                "DELETE FROM facts WHERE project=? AND id=?",
                params![self.project, id]
            )? == 1,
            MemoryInput("Recuerdo no encontrado en este proyecto")
        );
        Ok(())
    }

    pub fn recall(&self, query: &str, hops: u8, limit: usize, bytes: usize) -> Result<Vec<Fact>> {
        self.cycle_root()?;
        ensure!(
            hops <= 2 && (1..=64).contains(&limit) && (2..=32768).contains(&bytes),
            MemoryInput("Usa 0–2 saltos, 1–64 resultados y 2–32768 bytes")
        );
        let terms = search_terms(query)?;
        let tx = self.db.unchecked_transaction()?;
        // FTS5 bm25 uses corpus-wide statistics even after filtering by project.
        // Score each distinct term once per field group, before the top-64 cut.
        // Only parameter indices are interpolated. FTS5 still tokenizes the terms.
        let matches = (2..=terms.len() + 1)
            .map(|i| format!(
                "SELECT rowid AS id, 2 AS weight FROM facts_search WHERE source MATCH ?{i}
                 UNION ALL
                 SELECT rowid, 1 FROM facts_search WHERE facts_search MATCH ('{{relation target}} : ' || ?{i})"
            ))
            .collect::<Vec<_>>()
            .join(" UNION ALL ");
        let mut seeds = tx.prepare(&format!(
            "{SELECT} JOIN ({matches}) AS hit ON hit.id=f.id
            WHERE f.project=?1 AND f.pending=0 AND f.excluded=0 AND coalesce(g.state,'')!='rejected'
            GROUP BY f.id ORDER BY f.pinned DESC, sum(hit.weight) DESC, f.id DESC LIMIT 64"
        ))?;
        let mut queue = VecDeque::new();
        let args = std::iter::once(&self.project).chain(terms.iter());
        for row in seeds.query_map(rusqlite::params_from_iter(args), fact)? {
            queue.push_back((row?, 0));
        }
        let mut adjacent = tx.prepare(&format!(
            "{SELECT} WHERE f.project=?1
            AND f.pending=0 AND f.excluded=0 AND (f.source=?2 COLLATE NOCASE OR f.target=?2 COLLATE NOCASE)
            AND (f.goal IS NULL OR ?3 IS NULL OR f.goal=?3)
            AND coalesce(g.state,'')!='rejected' ORDER BY f.id DESC LIMIT 16"
        ))?;
        let mut seen = HashSet::new();
        let mut expanded = HashSet::new();
        let mut hits = Vec::new();
        let mut used = 2;
        while let Some((item, level)) = queue.pop_front() {
            if !seen.insert(item.id) {
                continue;
            }
            let cost = serde_json::to_vec(&item)?.len() + usize::from(!hits.is_empty());
            if used + cost > bytes {
                continue;
            }
            used += cost;
            if level < hops && hits.len() + 1 < limit {
                for node in [&item.source, &item.target] {
                    if expanded.insert((node.to_lowercase(), item.goal)) {
                        for row in
                            adjacent.query_map(params![self.project, node, item.goal], fact)?
                        {
                            let next = row.context("Lectura de relación")?;
                            if !seen.contains(&next.id) {
                                queue.push_back((next, level + 1));
                            }
                        }
                    }
                }
            }
            hits.push(item);
            if hits.len() == limit {
                break;
            }
        }
        Ok(hits)
    }
}

/// Index only a relative Rust location and a lint identifier, never raw compiler output.
fn clippy_lints(detail: &str) -> Vec<(&str, String)> {
    let mut lines = detail.lines();
    let Some(header) = lines
        .next()
        .and_then(|s| s.strip_prefix("Validación fallida · "))
    else {
        return vec![];
    };
    if !header.starts_with("cargo clippy ")
        && !(header.starts_with("Componente ") && header.contains(": cargo clippy "))
    {
        return vec![];
    }
    let mut found = Vec::new();
    let mut path = None;
    for line in lines {
        let l = line.trim();
        if l.starts_with("error:") || l.starts_with("warning:") {
            path = None;
        }
        if let Some(loc) = l.strip_prefix("--> ") {
            path = loc.split(':').next().filter(|p| {
                p.ends_with(".rs")
                    && p.len() <= 256
                    && p.split('/').all(|part| {
                        !part.is_empty()
                            && !part.starts_with('.')
                            && part
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                    })
            });
        }
        if let Some(file) = path
            && let Some((_, rule)) = l.split_once("rust-lang.github.io/rust-clippy/")
            && let Some((_, id)) = rule.split_once("index.html#")
            && (1..=96).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            found.push((file, format!("clippy::{id}")));
            path = None;
        }
    }
    found
}

pub(super) fn index_failures(db: &rusqlite::Connection, goal: Option<i64>) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT g.project, g.id, e.created, e.detail FROM goals g JOIN events e ON g.id=e.goal
        WHERE g.kind='cycle' AND g.state='failed' AND (?1 IS NULL OR g.id=?1)
        AND e.state='running' AND e.detail LIKE 'Validación fallida · %'",
    )?;
    let mut rows = stmt.query([goal])?;
    while let Some(row) = rows.next()? {
        for (file, rule) in clippy_lints(&row.get::<_, String>(3)?) {
            db.execute(
                "INSERT OR IGNORE INTO facts(project,goal,source,relation,target,created)
                VALUES(?1,?2,?3,'falló_con',?4,?5)",
                params![
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    file,
                    rule,
                    row.get::<_, String>(2)?
                ],
            )?;
        }
    }
    Ok(())
}
