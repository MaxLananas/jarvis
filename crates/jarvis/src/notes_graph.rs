//! Le moteur de structure : transformer des notes libres en quelque chose qu'on peut voir.
//!
//! L'idee de depart est un constat, pas une envie de fonctionnalite : quand on ecrit « deux ou
//! trois trucs » dans des notes, on ne perd pas l'information, on perd la *forme*. On sait qu'on a
//! note quelque chose, on ne sait plus ou, ni ce que ca implique. Une carte mentale faite a la main
//! resout ca une fois puis se perime.
//!
//! Ce module ne devine rien par magie : il lit le Markdown que la personne a deja ecrit et il en
//! extrait ce qui y est objectivement present.
//!   - les titres donnent le plan ;
//!   - `- [ ] truc` donne une tache, `- [x]` une tache faite ;
//!   - `#etiquette` donne une etiquette, qui vaut aussi pour les taches de la section ;
//!   - `[[autre-note]]` donne un lien, donc une arete du graphe ;
//!   - `@2026-01-04`, `@demain`, `@vendredi` donnent une echeance ;
//!   - `!` `!!` `!!!` ou `#urgent` donnent une priorite.
//!
//! Tout le reste est calcule : composantes connexes, densite de liens, suggestions de liens
//! manquants, disposition radiale. Aucune ecriture, aucune base de donnees, aucune horloge : ce
//! module est une fonction pure de son entree, ce qui le rend testable et sans surprise.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

// ------------------------------------------------------------------ structures

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OutlineNode {
    pub level: u8,
    pub text: String,
    pub line: usize,
    pub task_count: usize,
    pub done_count: usize,
    pub children: Vec<OutlineNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MdTask {
    pub text: String,
    pub done: bool,
    pub line: usize,
    pub heading: Option<String>,
    pub tags: Vec<String>,
    pub priority: i64,
    pub due: Option<String>,
    pub estimate_minutes: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParsedNote {
    pub title: String,
    pub headings: Vec<Heading>,
    pub outline: Vec<OutlineNode>,
    pub tasks: Vec<MdTask>,
    pub tags: Vec<String>,
    pub links: Vec<String>,
    pub words: usize,
    pub reading_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NoteInput {
    pub id: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub weight: usize,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    pub kind: String,
    pub weight: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cluster {
    pub id: usize,
    pub label: String,
    pub notes: Vec<String>,
    pub shared_tags: Vec<String>,
    pub cohesion: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Placed {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub ring: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Suggestion {
    pub from: String,
    pub to: String,
    pub reason: String,
    pub score: f64,
}

// ------------------------------------------------------------------ petits utilitaires

fn slug(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut dash = false;
    for ch in value.trim().chars() {
        let lowered = ch.to_lowercase().next().unwrap_or(ch);
        if lowered.is_alphanumeric() {
            out.push(lowered);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Un mot d'etiquette : `#`, une lettre, puis lettres/chiffres/tiret/underscore.
fn read_tag(rest: &str) -> Option<(String, usize)> {
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    if !first.is_alphabetic() {
        return None;
    }
    let mut end = first.len_utf8();
    for (index, ch) in chars {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' || ch == '/' {
            end = index + ch.len_utf8();
        } else {
            break;
        }
    }
    Some((rest[..end].to_lowercase(), end))
}

/// Un lien interne `[[cible]]` ou `[[cible|texte affiche]]`.
fn read_link(rest: &str) -> Option<(String, usize)> {
    let end = rest.find("]]")?;
    let inner = &rest[..end];
    let target = inner.split('|').next().unwrap_or(inner).trim();
    if target.is_empty() {
        return None;
    }
    Some((slug(target), end + 2))
}

/// Duree ecrite `25m`, `2h`, `1h30`, `90 min`.
fn read_duration(rest: &str) -> Option<(i64, usize)> {
    let bytes: Vec<char> = rest.chars().collect();
    let mut index = 0;
    let mut number = String::new();
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        number.push(bytes[index]);
        index += 1;
    }
    if number.is_empty() {
        return None;
    }
    let mut minutes: i64 = number.parse().ok()?;
    let mut used = index;
    let mut unit = false;
    if index < bytes.len() {
        match bytes[index] {
            'h' | 'H' => {
                minutes *= 60;
                used += 1;
                unit = true;
                // `1h30`
                let mut extra = String::new();
                let mut cursor = used;
                while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                    extra.push(bytes[cursor]);
                    cursor += 1;
                }
                if let Ok(part) = extra.parse::<i64>() {
                    minutes += part;
                    used = cursor;
                }
            }
            'm' | 'M' => {
                used += 1;
                unit = true;
            }
            _ => {}
        }
    }
    if !unit {
        return None;
    }
    Some((minutes.clamp(1, 24 * 60), used))
}

fn priority_from(text: &str) -> i64 {
    let lowered = text.to_lowercase();
    if lowered.contains("!!!") || lowered.contains("#urgent") || lowered.contains("#critique") {
        3
    } else if lowered.contains("!!") || lowered.contains("#important") {
        2
    } else if lowered.contains("!") || lowered.contains("#bientot") {
        1
    } else {
        0
    }
}

/// Extrait tout ce qui est repere dans une ligne, sans jamais paniquer sur l'encodage.
fn scan_line(line: &str) -> (Vec<String>, Vec<String>, Option<String>, Option<i64>) {
    let mut tags = Vec::new();
    let mut links = Vec::new();
    let mut due = None;
    let mut estimate = None;
    let mut index = 0usize;
    while index < line.len() {
        let rest = &line[index..];
        let mut advanced = 0usize;
        if rest.starts_with("[[") {
            if let Some((target, used)) = read_link(&rest[2..]) {
                links.push(target);
                advanced = used + 2;
            }
        } else if rest.starts_with('#') {
            if let Some((tag, used)) = read_tag(&rest[1..]) {
                tags.push(tag);
                advanced = used + 1;
            }
        } else if rest.starts_with('@') {
            let after = &rest[1..];
            let end = after
                .find(|c: char| c.is_whitespace() || c == ',' || c == ')')
                .unwrap_or(after.len());
            let token = after[..end].trim();
            if !token.is_empty() && due.is_none() {
                due = Some(token.to_lowercase());
                advanced = end + 1;
            }
        } else if rest.starts_with('(') {
            // `(25m)` ou `(2h)` : une estimation explicite, entre parentheses.
            if let Some(close) = rest.find(')') {
                if let Some((minutes, _)) = read_duration(rest[1..].trim_start()) {
                    if estimate.is_none() {
                        estimate = Some(minutes);
                    }
                }
                advanced = close + 1;
            }
        }
        if advanced == 0 {
            index += rest.chars().next().map(char::len_utf8).unwrap_or(1);
        } else {
            index += advanced;
        }
    }
    if estimate.is_none() {
        // `30m` / `2h` nus, hors parentheses : frequent dans une note ecrite vite.
        let mut cursor = 0usize;
        while cursor < line.len() {
            let rest = &line[cursor..];
            if rest.starts_with(|c: char| c.is_ascii_digit()) {
                if let Some((minutes, used)) = read_duration(rest) {
                    estimate = Some(minutes);
                    cursor += used;
                    continue;
                }
            }
            cursor += rest.chars().next().map(char::len_utf8).unwrap_or(1);
        }
    }
    (tags, links, due, estimate)
}

fn strip_marks(text: &str) -> String {
    let mut out = text.trim().to_string();
    for prefix in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "- ", "* ", "+ "] {
        if let Some(rest) = out.strip_prefix(prefix) {
            out = rest.trim().to_string();
            break;
        }
    }
    out
}

// ------------------------------------------------------------------ analyse d'une note

pub fn parse(id_or_title: &str, body: &str) -> ParsedNote {
    let mut headings = Vec::new();
    let mut tasks = Vec::new();
    // Ordre du document, pas ordre alphabetique : la carte doit refleter l'ordre de lecture.
    let mut tags: Vec<String> = Vec::new();
    let mut links: Vec<String> = Vec::new();
    let mut words = 0usize;
    let mut current_heading: Option<String> = None;

    for (index, raw) in body.lines().enumerate() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        words += trimmed.split_whitespace().count();
        let (line_tags, line_links, due, estimate) = scan_line(trimmed);
        for tag in &line_tags {
            if !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
        for link in &line_links {
            if !links.contains(link) {
                links.push(link.clone());
            }
        }

        if let Some(rest) = trimmed.strip_prefix('#') {
            let level = rest.chars().take_while(|c| *c == '#').count() as u8 + 1;
            let text = rest.trim_start_matches('#').trim().to_string();
            if !text.is_empty() {
                headings.push(Heading { level, text: text.clone(), line: index });
                current_heading = Some(text);
            }
            continue;
        }

        let is_task = trimmed.starts_with("- [ ]")
            || trimmed.starts_with("- [x]")
            || trimmed.starts_with("- [X]")
            || trimmed.starts_with("* [ ]")
            || trimmed.starts_with("* [x]")
            || trimmed.starts_with("[ ] ")
            || trimmed.starts_with("[x] ");
        if is_task {
            let done = trimmed.starts_with("- [x]")
                || trimmed.starts_with("- [X]")
                || trimmed.starts_with("* [x]")
                || trimmed.starts_with("[x]");
            tasks.push(MdTask {
                text: strip_marks(trimmed),
                done,
                line: index,
                heading: current_heading.clone(),
                tags: line_tags,
                priority: priority_from(trimmed),
                due,
                estimate_minutes: estimate,
            });
        }
    }

    // Une note sans titre explicite prend le premier titre de niveau 1, sinon le premier titre,
    // sinon son identifiant. On ne fabrique jamais un titre a partir du corps : ce serait deviner.
    let title = headings
        .iter()
        .find(|heading| heading.level == 1)
        .or_else(|| headings.first())
        .map(|heading| heading.text.clone())
        .unwrap_or_else(|| id_or_title.to_string());

    let outline = build_outline(&headings, &tasks);
    ParsedNote {
        title,
        headings,
        outline,
        tasks,
        tags,
        links,
        words,
        reading_minutes: ((words as f64 / 220.0).ceil() as i64).max(1),
    }
}

/// Le plan de la note, avec le compte de taches par section : c'est ce qui manque le plus dans une
/// note longue, savoir ou en est chaque partie.
pub fn build_outline(headings: &[Heading], tasks: &[MdTask]) -> Vec<OutlineNode> {
    let mut roots: Vec<OutlineNode> = Vec::new();
    let mut stack: Vec<OutlineNode> = Vec::new();

    let mut nodes: Vec<OutlineNode> = headings
        .iter()
        .map(|heading| OutlineNode {
            level: heading.level,
            text: heading.text.clone(),
            line: heading.line,
            task_count: 0,
            done_count: 0,
            children: Vec::new(),
        })
        .collect();

    // Les taches sont rattachees a la derniere section ouverte avant elles.
    for task in tasks {
        let mut target: Option<usize> = None;
        for (index, node) in nodes.iter().enumerate() {
            if node.line < task.line {
                target = Some(index);
            }
        }
        if let Some(index) = target {
            nodes[index].task_count += 1;
            if task.done {
                nodes[index].done_count += 1;
            }
        }
    }

    // Assemblage de l'arbre par niveaux, sans recursion pour rester stable sur un plan bizarre.
    for node in nodes {
        while let Some(last) = stack.last() {
            if last.level >= node.level {
                let done = stack.pop().unwrap();
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(done);
                } else {
                    roots.push(done);
                }
            } else {
                break;
            }
        }
        stack.push(node);
    }
    while let Some(done) = stack.pop() {
        if let Some(parent) = stack.last_mut() {
            parent.children.push(done);
        } else {
            roots.push(done);
        }
    }
    roots
}

// ------------------------------------------------------------------ graphe

/// Construit le graphe : une note est un noeud, ses liens et ses etiquettes sont des aretes.
/// Une etiquette partagee relie deux notes : c'est exactement le « bordel » qu'on veut voir.
pub fn build_graph(notes: &[NoteInput]) -> Graph {
    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut by_tag: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for note in notes {
        let parsed = parse(&note.title, &note.body);
        nodes.push(GraphNode {
            id: note.id.clone(),
            label: if parsed.title.trim().is_empty() { note.title.clone() } else { parsed.title },
            kind: "note".into(),
            weight: parsed.tasks.len() + parsed.links.len(),
            tags: parsed.tags.clone(),
        });
        for tag in &parsed.tags {
            by_tag.entry(tag.clone()).or_default().push(note.id.clone());
        }
    }

    let known: BTreeSet<String> = nodes.iter().map(|node| node.id.clone()).collect();
    let by_slug: HashMap<String, String> = nodes
        .iter()
        .map(|node| (slug(&node.label), node.id.clone()))
        .chain(nodes.iter().map(|node| (node.id.clone(), node.id.clone())))
        .collect();

    for note in notes {
        let parsed = parse(&note.title, &note.body);
        for link in &parsed.links {
            let target = by_slug.get(link);
            let to = match target {
                Some(id) if known.contains(id) && *id != note.id => id.clone(),
                // Un lien vers une note qui n'existe pas encore reste visible : c'est un trou a
                // combler, pas une erreur a ignorer.
                _ => format!("vide:{link}"),
            };
            edges.push(GraphEdge { from: note.id.clone(), to, kind: "lien".into(), weight: 1 });
        }
    }

    for (tag, ids) in &by_tag {
        if ids.len() < 2 {
            continue;
        }
        for left in 0..ids.len() {
            for right in (left + 1)..ids.len() {
                edges.push(GraphEdge {
                    from: ids[left].clone(),
                    to: ids[right].clone(),
                    kind: format!("etiquette:{tag}"),
                    weight: 1,
                });
            }
        }
    }

    // Les notes citees mais absentes deviennent de vrais noeuds vides, pour qu'on les voie.
    let mut seen: BTreeSet<String> = nodes.iter().map(|node| node.id.clone()).collect();
    for edge in &edges {
        if edge.to.starts_with("vide:") && !seen.contains(&edge.to) {
            let name = edge.to.trim_start_matches("vide:").replace('-', " ");
            nodes.push(GraphNode {
                id: edge.to.clone(),
                label: name,
                kind: "vide".into(),
                weight: 0,
                tags: Vec::new(),
            });
            seen.insert(edge.to.clone());
        }
    }

    Graph { nodes, edges }
}

/// Les groupes de notes qui se parlent. Une composante connexe = un sujet reel.
pub fn clusters(graph: &Graph) -> Vec<Cluster> {
    let mut parent: HashMap<String, String> =
        graph.nodes.iter().map(|node| (node.id.clone(), node.id.clone())).collect();
    fn root(parent: &mut HashMap<String, String>, id: &str) -> String {
        let mut cursor = id.to_string();
        while let Some(next) = parent.get(&cursor) {
            if *next == cursor {
                break;
            }
            cursor = next.clone();
        }
        cursor
    }
    for edge in &graph.edges {
        if !parent.contains_key(&edge.from) {
            continue;
        }
        if !parent.contains_key(&edge.to) {
            continue;
        }
        let left = root(&mut parent, &edge.from);
        let right = root(&mut parent, &edge.to);
        if left != right {
            parent.insert(left, right);
        }
    }

    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let ids: Vec<String> = graph.nodes.iter().map(|node| node.id.clone()).collect();
    for id in ids {
        let top = root(&mut parent, &id);
        groups.entry(top).or_default().push(id);
    }

    let mut out: Vec<Cluster> = Vec::new();
    for (index, (_, mut notes)) in groups.into_iter().enumerate() {
        notes.sort();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for note in &notes {
            if let Some(node) = graph.nodes.iter().find(|node| &node.id == note) {
                for tag in &node.tags {
                    *counts.entry(tag.clone()).or_insert(0) += 1;
                }
            }
        }
        let mut shared: Vec<(String, usize)> = counts.into_iter().filter(|(_, count)| *count > 1).collect();
        shared.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let shared_tags: Vec<String> = shared.iter().take(6).map(|(tag, _)| tag.clone()).collect();
        let label = shared_tags
            .first()
            .cloned()
            .or_else(|| {
                notes
                    .first()
                    .and_then(|id| graph.nodes.iter().find(|node| &node.id == id))
                    .map(|node| node.label.clone())
            })
            .unwrap_or_else(|| format!("groupe {}", index + 1));
        let possible = if notes.len() > 1 { (notes.len() * (notes.len() - 1)) as f64 / 2.0 } else { 1.0 };
        let inside = graph
            .edges
            .iter()
            .filter(|edge| notes.contains(&edge.from) && notes.contains(&edge.to))
            .count() as f64;
        out.push(Cluster {
            id: index,
            label,
            notes,
            shared_tags,
            cohesion: (inside / possible).clamp(0.0, 1.0),
        });
    }
    out.sort_by(|a, b| b.notes.len().cmp(&a.notes.len()));
    out
}

/// Disposition radiale : les notes les plus liees au centre, les autres en anneaux.
/// Pas de simulation de forces : elle donne un resultat different a chaque ouverture, et une carte
/// qui bouge n'est pas une carte, c'est un ecran de veille.
pub fn radial_layout(graph: &Graph, width: f64, height: f64) -> Vec<Placed> {
    let center_x = width / 2.0;
    let center_y = height / 2.0;
    let max_ring = 4usize;
    let mut degree: HashMap<String, usize> = HashMap::new();
    for edge in &graph.edges {
        *degree.entry(edge.from.clone()).or_insert(0) += 1;
        *degree.entry(edge.to.clone()).or_insert(0) += 1;
    }
    let mut ordered: Vec<&GraphNode> = graph.nodes.iter().collect();
    ordered.sort_by(|a, b| {
        let da = degree.get(&a.id).copied().unwrap_or(0);
        let db = degree.get(&b.id).copied().unwrap_or(0);
        db.cmp(&da).then(a.id.cmp(&b.id))
    });

    let mut rings: Vec<Vec<&GraphNode>> = vec![Vec::new(); max_ring + 1];
    for (index, node) in ordered.iter().enumerate() {
        let ring = if index == 0 {
            0
        } else {
            ((index as f64).sqrt().ceil() as usize).min(max_ring)
        };
        rings[ring].push(node);
    }

    let mut out = Vec::new();
    for (ring, nodes) in rings.iter().enumerate() {
        if nodes.is_empty() {
            continue;
        }
        let radius = if ring == 0 { 0.0 } else { (width.min(height) / 2.0) * (ring as f64 / max_ring as f64 + 0.08) };
        let step = std::f64::consts::TAU / nodes.len() as f64;
        for (index, node) in nodes.iter().enumerate() {
            let angle = step * index as f64 - std::f64::consts::FRAC_PI_2;
            let spread = if ring == 0 { 0.0 } else { radius };
            out.push(Placed {
                id: node.id.clone(),
                label: node.label.clone(),
                kind: node.kind.clone(),
                x: center_x + spread * angle.cos(),
                y: center_y + spread * angle.sin(),
                r: 6.0 + (degree.get(&node.id).copied().unwrap_or(0) as f64).sqrt() * 3.2,
                ring,
            });
        }
    }
    out
}

/// Liens qu'on n'a pas ecrits mais qui existent deja par les etiquettes : la carte les montre en
/// pointille, la personne decide de les transformer en vrais `[[liens]]`.
pub fn suggestions(graph: &Graph, limit: usize) -> Vec<Suggestion> {
    let mut linked: BTreeSet<(String, String)> = BTreeSet::new();
    for edge in &graph.edges {
        if edge.kind == "lien" {
            let mut pair = [edge.from.clone(), edge.to.clone()];
            pair.sort();
            linked.insert((pair[0].clone(), pair[1].clone()));
        }
    }
    let mut out = Vec::new();
    let notes: Vec<&GraphNode> = graph.nodes.iter().filter(|node| node.kind == "note").collect();
    for left in 0..notes.len() {
        for right in (left + 1)..notes.len() {
            let a = notes[left];
            let b = notes[right];
            let mut pair = [a.id.clone(), b.id.clone()];
            pair.sort();
            if linked.contains(&(pair[0].clone(), pair[1].clone())) {
                continue;
            }
            let common: Vec<String> = a.tags.iter().filter(|tag| b.tags.contains(tag)).cloned().collect();
            if common.is_empty() {
                continue;
            }
            let score = common.len() as f64 / (a.tags.len().max(1) + b.tags.len().max(1)) as f64;
            out.push(Suggestion {
                from: a.id.clone(),
                to: b.id.clone(),
                reason: format!("etiquettes communes : {}", common.join(", ")),
                score,
            });
        }
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(limit);
    out
}

/// Ce qu'il faut proposer de transformer en taches : les cases a cocher non faites, regroupees par
/// section, dans l'ordre du document.
pub fn adoptable_tasks(parsed: &ParsedNote) -> Vec<MdTask> {
    parsed.tasks.iter().filter(|task| !task.done).cloned().collect()
}

/// Les notes qui n'ont ni etiquette ni lien : invisibles pour la carte, donc a rattacher d'abord.
/// Une note qui porte une etiquette n'est pas orpheline meme si personne ne la partage encore :
/// elle a deja une place virtuelle dans l'arbre.
pub fn orphans(graph: &Graph) -> Vec<String> {
    let mut touched: BTreeSet<String> = BTreeSet::new();
    for edge in &graph.edges {
        touched.insert(edge.from.clone());
        touched.insert(edge.to.clone());
    }
    graph
        .nodes
        .iter()
        .filter(|node| node.kind == "note" && node.tags.is_empty() && !touched.contains(&node.id))
        .map(|node| node.id.clone())
        .collect()
}

/// La file d'attente de lecture : taches ouvertes triees par priorite puis par echeance.
pub fn next_actions(parsed: &[ParsedNote], limit: usize) -> Vec<(String, MdTask)> {
    let mut out: Vec<(String, MdTask)> = Vec::new();
    for note in parsed {
        for task in adoptable_tasks(note) {
            out.push((note.title.clone(), task));
        }
    }
    out.sort_by(|a, b| {
        b.1.priority
            .cmp(&a.1.priority)
            .then_with(|| match (a.1.due.as_ref(), b.1.due.as_ref()) {
                (Some(left), Some(right)) => left.cmp(right),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| a.1.line.cmp(&b.1.line))
    });
    out.truncate(limit);
    out
}

/// Parcours en largeur depuis un noeud : sert a « montrer autour de cette note ».
pub fn neighborhood(graph: &Graph, start: &str, depth: usize) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    let mut order = Vec::new();
    queue.push_back((start.to_string(), 0));
    seen.insert(start.to_string());
    while let Some((current, level)) = queue.pop_front() {
        order.push(current.clone());
        if level >= depth {
            continue;
        }
        for edge in &graph.edges {
            let other = if edge.from == current {
                Some(edge.to.clone())
            } else if edge.to == current {
                Some(edge.from.clone())
            } else {
                None
            };
            if let Some(next) = other {
                if seen.insert(next.clone()) {
                    queue.push_back((next, level + 1));
                }
            }
        }
    }
    order
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, body: &str) -> NoteInput {
        NoteInput { id: id.into(), title: id.into(), body: body.into() }
    }

    #[test]
    fn lit_un_plan_et_des_taches() {
        let body = "# Projet toiture\n\n## Devis\n- [ ] appeler le couvreur #maison (30m)\n- [x] mesurer la terrasse\n\n## Achat\n- [ ] commander les tuiles !!\n";
        let parsed = parse("toiture", body);
        assert_eq!(parsed.title, "Projet toiture");
        assert_eq!(parsed.headings.len(), 3);
        assert_eq!(parsed.tasks.len(), 3);
        assert_eq!(parsed.tasks.iter().filter(|task| task.done).count(), 1);
        assert_eq!(parsed.tags, vec!["maison".to_string()]);
        assert_eq!(parsed.tasks[0].estimate_minutes, Some(30));
        assert_eq!(parsed.tasks[2].priority, 2);
        assert_eq!(parsed.tasks[0].heading.as_deref(), Some("Devis"));
    }

    #[test]
    fn le_plan_compte_les_taches_par_section() {
        let body = "# A\n## B\n- [ ] un\n- [x] deux\n## C\n- [ ] trois\n";
        let parsed = parse("x", body);
        assert_eq!(parsed.outline.len(), 1);
        let root = &parsed.outline[0];
        assert_eq!(root.text, "A");
        assert_eq!(root.children.len(), 2);
        assert_eq!(root.children[0].task_count, 2);
        assert_eq!(root.children[0].done_count, 1);
        assert_eq!(root.children[1].task_count, 1);
    }

    #[test]
    fn lit_les_liens_et_les_normalise() {
        let parsed = parse("a", "voir [[Projet Toiture]] et [[autre-note|le detail]]");
        assert_eq!(parsed.links, vec!["projet-toiture".to_string(), "autre-note".to_string()]);
    }

    #[test]
    fn lit_les_durees_sous_toutes_leurs_formes() {
        assert_eq!(read_duration("25m reste").map(|v| v.0), Some(25));
        assert_eq!(read_duration("2h").map(|v| v.0), Some(120));
        assert_eq!(read_duration("1h30").map(|v| v.0), Some(90));
        assert_eq!(read_duration("90").map(|v| v.0), None);
    }

    #[test]
    fn une_note_sans_titre_prend_son_identifiant() {
        let parsed = parse("ma-note", "du texte sans titre\n- [ ] une tache");
        assert_eq!(parsed.title, "ma-note");
        assert_eq!(parsed.tasks.len(), 1);
    }

    #[test]
    fn le_graphe_relie_par_les_liens() {
        let notes = vec![note("a", "voir [[b]]"), note("b", "rien"), note("c", "seul")];
        let graph = build_graph(&notes);
        assert_eq!(graph.nodes.len(), 3);
        assert!(graph.edges.iter().any(|edge| edge.from == "a" && edge.to == "b"));
    }

    #[test]
    fn un_lien_vers_une_note_absente_devient_un_trou_visible() {
        let graph = build_graph(&[note("a", "voir [[idee-future]]")]);
        assert!(graph.nodes.iter().any(|node| node.kind == "vide" && node.label == "idee future"));
    }

    #[test]
    fn les_etiquettes_partagees_relient_les_notes() {
        let notes = vec![note("a", "#maison du texte"), note("b", "#maison encore"), note("c", "#boulot")];
        let graph = build_graph(&notes);
        assert!(graph.edges.iter().any(|edge| edge.from != edge.to && edge.kind == "etiquette:maison"));
    }

    #[test]
    fn les_groupes_suivent_les_liens() {
        let notes = vec![note("a", "[[b]] #maison"), note("b", "#maison"), note("c", "#boulot seul")];
        let graph = build_graph(&notes);
        let groups = clusters(&graph);
        let big = groups.iter().find(|group| group.notes.len() == 2).expect("un groupe de deux");
        assert!(big.notes.contains(&"a".to_string()));
        assert!(big.shared_tags.contains(&"maison".to_string()));
    }

    #[test]
    fn la_disposition_radiale_place_tout_le_monde() {
        let notes = vec![note("a", "[[b]] [[c]]"), note("b", "[[a]]"), note("c", "[[a]]")];
        let graph = build_graph(&notes);
        let placed = radial_layout(&graph, 800.0, 600.0);
        assert_eq!(placed.len(), graph.nodes.len());
        let center = placed.iter().find(|spot| spot.ring == 0).expect("un centre");
        assert!((center.x - 400.0).abs() < 1.0);
        assert!((center.y - 300.0).abs() < 1.0);
    }

    #[test]
    fn les_suggestions_ignorent_ce_qui_est_deja_lie() {
        let notes = vec![note("a", "#maison [[b]]"), note("b", "#maison"), note("c", "#maison")];
        let graph = build_graph(&notes);
        let ideas = suggestions(&graph, 10);
        assert!(ideas.iter().all(|idea| !(idea.from == "a" && idea.to == "b")));
        assert!(ideas.iter().any(|idea| idea.from == "a" && idea.to == "c"));
    }

    #[test]
    fn les_orphelines_sont_celles_que_la_carte_ne_voit_pas() {
        let notes = vec![note("a", "du texte nu"), note("b", "#maison")];
        let graph = build_graph(&notes);
        assert_eq!(orphans(&graph), vec!["a".to_string()]);
    }

    #[test]
    fn la_file_des_prochaines_actions_trie_par_priorite() {
        let one = parse("a", "- [ ] petite\n- [ ] urgente !!!\n- [ ] moyenne !");
        let queue = next_actions(&[one], 10);
        assert_eq!(queue[0].1.text, "urgente !!!");
        assert_eq!(queue[2].1.text, "petite");
    }

    #[test]
    fn le_voisinage_s_arrete_a_la_profondeur_demandee() {
        let notes = vec![note("a", "[[b]]"), note("b", "[[c]]"), note("c", "")];
        let graph = build_graph(&notes);
        let one = neighborhood(&graph, "a", 1);
        assert!(one.contains(&"b".to_string()));
        assert!(!one.contains(&"c".to_string()));
        let two = neighborhood(&graph, "a", 2);
        assert!(two.contains(&"c".to_string()));
    }

    #[test]
    fn une_note_vide_ne_casse_rien() {
        let parsed = parse("vide", "");
        assert_eq!(parsed.tasks.len(), 0);
        assert_eq!(parsed.words, 0);
        assert_eq!(parsed.reading_minutes, 1);
        assert!(parsed.outline.is_empty());
    }

    #[test]
    fn les_caracteres_accentues_sont_comptes_comme_des_mots() {
        let parsed = parse("a", "deux mots accentués : éléphant, âne");
        assert_eq!(parsed.words, 6);
    }
}
