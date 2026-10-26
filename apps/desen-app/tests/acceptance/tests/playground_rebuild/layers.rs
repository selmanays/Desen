//! The review's Layers oracle: authored source order, with each instance's
//! expanded tree inserted beneath it. It reads K and the public canvas API,
//! independently of the editor's derived state and row expressions.

use std::collections::{BTreeMap, BTreeSet};

use desen_core::eval::package_map::package_value;
use desen_core::value::Value;

use super::script::AnswerKey;
use super::ui;

pub struct Row {
    pub id: String,
    pub source: String,
    pub name: String,
    pub runtime: bool,
    pub branch: bool,
    pub index: Option<usize>,
}

pub struct Node {
    pub id: String,
    pub source: String,
    pub name: String,
    pub instance: bool,
    children: Vec<Node>,
}

pub struct Review {
    pub rows: Vec<Row>,
    roots: Vec<Node>,
}

impl Review {
    pub fn drawing_order(&self) -> Vec<&str> {
        let mut nodes = Vec::new();
        for root in &self.roots {
            root.preorder(&mut nodes);
        }
        nodes.into_iter().map(|node| node.id.as_str()).collect()
    }

    pub fn path(&self, identity: &str) -> Option<Vec<&Node>> {
        let mut path = Vec::new();
        self.roots.iter().any(|root| root.path(identity, &mut path)).then_some(path)
    }

    pub fn row(&self, node: &Node) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == node.id).or_else(|| {
            self.rows.iter().find(|row| row.id.split("@example:").next() == Some(node.source.as_str()))
        })
    }
}

fn field<'v>(value: &'v Value, name: &str) -> Result<&'v Value, String> {
    let Value::Record(record) = value else { return Err("canvas node is not a record".into()) };
    record.get(name).ok_or_else(|| format!("canvas node has no `{name}`"))
}

fn text(value: &Value, name: &str) -> Result<String, String> {
    let Value::Text(text) = field(value, name)? else {
        return Err(format!("canvas node's `{name}` is not text"));
    };
    Ok(text.to_string())
}

impl Node {
    fn read(value: &Value) -> Result<Node, String> {
        let Value::List(children) = field(value, "children")? else {
            return Err("canvas children are not a list".into());
        };
        let instance = match field(value, "template")? {
            Value::None => false,
            Value::Text(_) => true,
            _ => return Err("canvas template is neither text nor none".into()),
        };
        Ok(Node {
            id: text(value, "id")?,
            source: text(value, "source")?,
            name: text(value, "name")?,
            instance,
            children: children.iter().map(Node::read).collect::<Result<_, _>>()?,
        })
    }

    fn path<'n>(&'n self, identity: &str, path: &mut Vec<&'n Node>) -> bool {
        path.push(self);
        if self.id == identity || self.children.iter().any(|child| child.path(identity, path)) {
            return true;
        }
        path.pop();
        false
    }

    fn preorder<'n>(&'n self, out: &mut Vec<&'n Node>) {
        out.push(self);
        for child in &self.children {
            child.preorder(out);
        }
    }
}

fn inside(child: &str, parent: &str) -> bool {
    child.strip_prefix(parent).is_some_and(|rest| rest.starts_with('/'))
}

fn source_id(source: &str, index: Option<usize>) -> String {
    match index {
        Some(index) if index > 0 => format!("{source}@example:{index}"),
        _ => source.to_string(),
    }
}

/// All rows, including the children of initially folded variant branches.
pub fn review(k: &AnswerKey, file: &str) -> Result<Review, String> {
    let document = package_value(&k.folder);
    let things = ui::page_things(k.package(), file);
    let template = file.starts_with("templates/");
    let mut out = Vec::new();
    let mut roots = Vec::new();
    for (root, _, thing) in things.iter().filter(|(_, depth, _)| *depth == 0) {
        let (Value::List(examples), _) = desen_core::runtime::examples(&document, root)
            .map_err(|e| format!("examples of `{root}`: {}", e.message))?
        else {
            return Err(format!("examples of `{root}` are not a list"));
        };
        let mut drawings = Vec::new();
        for (index, example) in examples.iter().enumerate() {
            let viewport = Value::record(
                [("width".into(), Value::Number(0.0)), ("height".into(), Value::Number(0.0))]
                    .into_iter()
                    .collect(),
            );
            let scope = Value::record(
                [
                    (
                        "environment".into(),
                        Value::record([("viewport".into(), viewport)].into_iter().collect()),
                    ),
                    ("modes".into(), Value::record(Default::default())),
                    ("arguments".into(), Value::record(Default::default())),
                    ("states".into(), Value::record(Default::default())),
                    ("data".into(), Value::record(Default::default())),
                    ("statuses".into(), Value::record(Default::default())),
                    ("forced".into(), Value::record(Default::default())),
                    ("example".into(), example.clone()),
                    ("now".into(), Value::Time(2.0)),
                    ("seed".into(), Value::Number(0.0)),
                ]
                .into_iter()
                .collect(),
            );
            let (Value::List(nodes), _) = desen_core::runtime::expand(&document, root, &scope)
                .map_err(|e| format!("expanding `{root}`: {}", e.message))?
            else {
                return Err(format!("expansion of `{root}` is not a list"));
            };
            drawings.push((index, nodes.iter().map(Node::read).collect::<Result<Vec<_>, _>>()?));
        }
        let authored: Vec<_> = things.iter().filter(|(id, _, _)| id == root || inside(id, root)).collect();
        if template {
            out.push(Row {
                id: root.clone(),
                source: root.clone(),
                name: thing.name.clone(),
                runtime: false,
                branch: false,
                index: None,
            });
            for (index, example) in examples.iter().enumerate() {
                out.push(Row {
                    id: format!("{root}@example:{index}"),
                    source: root.clone(),
                    name: match example {
                        Value::Symbol(name) => name.to_string(),
                        Value::None => "default".into(),
                        _ => return Err(format!("invalid example of `{root}`")),
                    },
                    runtime: false,
                    branch: true,
                    index: Some(index),
                });
                let nodes: Vec<_> = drawings[index].1.iter().collect();
                append_sources(&mut out, &authored[1..], &nodes, Some(index));
            }
        } else {
            let nodes: Vec<_> = drawings.iter().flat_map(|(_, roots)| roots).collect();
            append_sources(&mut out, &authored, &nodes, None);
        }
        roots.extend(drawings.into_iter().flat_map(|(_, nodes)| nodes));
    }
    let mut ids = BTreeSet::new();
    if let Some(row) = out.iter().find(|row| !ids.insert(row.id.clone())) {
        return Err(format!("Layers oracle repeats `{}`", row.id));
    }
    Ok(Review { rows: out, roots })
}

fn append_sources(
    out: &mut Vec<Row>,
    authored: &[&(String, usize, &desen_core::syntax::document::Thing)],
    roots: &[&Node],
    index: Option<usize>,
) {
    let mut nodes = Vec::new();
    for root in roots {
        root.preorder(&mut nodes);
    }
    let mut covered = BTreeSet::new();
    for (source, _, thing) in authored {
        if covered.contains(source) {
            continue;
        }
        let owner = source_id(source, index);
        out.push(Row {
            id: owner.clone(),
            source: source.clone(),
            name: thing.name.clone(),
            runtime: false,
            branch: false,
            index,
        });
        if thing.property("structure.instance").is_none() {
            continue;
        }
        let descendants: Vec<_> = authored.iter().filter(|(id, _, _)| inside(id, source)).collect();
        covered.extend(descendants.iter().map(|(id, _, _)| id.clone()));
        let mut runtime = Vec::new();
        for node in nodes.iter().filter(|node| node.source == *source) {
            for child in &node.children {
                child.preorder(&mut runtime);
            }
        }
        let mut firsts = BTreeMap::new();
        let mut row_ids = BTreeMap::new();
        for node in &runtime {
            let first = !firsts.contains_key(&node.source);
            firsts.entry(node.source.clone()).or_insert_with(|| node.id.clone());
            let id = if first && descendants.iter().any(|(source, _, _)| **source == node.source) {
                source_id(&node.source, index)
            } else {
                node.id.clone()
            };
            row_ids.insert(node.id.clone(), id);
        }
        // A source below an unmounted node has no expanded node. Keep it
        // below its nearest expanded source ancestor, in authored order.
        let mut missing: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for (id, _, child) in &descendants {
            if firsts.contains_key(id) {
                continue;
            }
            let mut parent = id.as_str();
            let attachment = loop {
                parent = parent.rsplit_once('/').unwrap().0;
                if parent == source {
                    break owner.clone();
                }
                if let Some(runtime) = firsts.get(parent) {
                    break row_ids[runtime].clone();
                }
            };
            missing.entry(attachment).or_default().push(Row {
                id: source_id(id, index),
                source: (*id).clone(),
                name: child.name.clone(),
                runtime: false,
                branch: false,
                index,
            });
        }
        out.extend(missing.remove(&owner).unwrap_or_default());
        for node in runtime {
            let id = row_ids[&node.id].clone();
            out.push(Row {
                id: id.clone(),
                source: node.source.clone(),
                name: node.name.clone(),
                runtime: true,
                branch: false,
                index,
            });
            out.extend(missing.remove(&id).unwrap_or_default());
        }
    }
}
