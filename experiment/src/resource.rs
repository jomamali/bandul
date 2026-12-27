//! Resource registry for the experiment.
//!
//! Assets are declared in `assets/resources.json` and resolved once at startup
//! into typed fields on [`Resources`], so draw/update code never does string
//! lookups or unwraps.
//!
//! Future alternative — NOT implemented; agents: ignore unless the user asks:
//! Alternative 1: typed handles / arena. An enum of resource IDs (or `Id<T>`
//! newtypes) indexing `Vec<Resource>` via `Index`, giving infallible,
//! compile-time-kind-safe lookups. Only worth it if the asset set becomes
//! dynamic (mods, per-level assets, hot-reload).

use std::collections::HashMap;
use std::fmt;

use macroquad::{
    color::Color,
    file::load_string,
    math::{Vec2, vec2},
    prelude::*,
    texture::{DrawTextureParams, FilterMode, Texture2D, draw_texture_ex, load_texture},
};
use serde::Deserialize;

const TEXTURE_SCALE: f32 = 1.3; // world units per pixel is 1 / 1000

#[derive(Deserialize, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum FilterDef {
    #[default]
    Linear,
    Nearest,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ResourceDef {
    Texture {
        id: String,
        path: String,
        #[serde(default)]
        filter: FilterDef,
        #[serde(default)]
        size: Option<[f32; 2]>,
        #[serde(default)]
        at: [f32; 2],
        #[serde(default)]
        snaps: HashMap<String, [f32; 2]>,
        #[serde(default)]
        reposition_handle: Option<[f32; 2]>,
    },
    Line {
        id: String,
        color: [f32; 4],
        width: f32,
    },
    Circle {
        id: String,
        color: [f32; 4],
        radius: f32,
    },
}

impl ResourceDef {
    fn id(&self) -> &str {
        match self {
            ResourceDef::Texture { id, .. }
            | ResourceDef::Line { id, .. }
            | ResourceDef::Circle { id, .. } => id,
        }
    }
}

pub(crate) struct TextureRes {
    texture: Texture2D,
    size: Vec2,
    at: Vec2,
    snaps: HashMap<String, Vec2>,
    reposition_handle: Option<Vec2>,
}

impl TextureRes {
    // the 'point' is relative to the texture
    pub fn get_snap(&self, name: &str) -> Vec2 {
        match self.snaps.get(name) {
            Some(loc) => vec2(
                (loc.x * self.size.x) + self.at.x,
                (loc.y * self.size.y) + self.at.y,
            ),
            None => vec2(0.0, 0.0),
        }
    }

    pub fn anchor(&self) -> Vec2 {
        vec2(self.at.x + self.size.x / 2.0, self.at.y)
    }

    pub fn reposition_handle(&self) -> Option<Vec2> {
        self.reposition_handle
    }

    pub fn draw_at(&self, offset: Vec2, color: Color) {
        draw_texture_ex(
            &self.texture,
            self.at.x + offset.x,
            self.at.y + offset.y,
            color,
            DrawTextureParams {
                dest_size: Some(self.size),
                flip_y: true,
                ..Default::default()
            },
        );
    }

    /// Screen-space thumbnail, used by the equipment cards.
    pub fn draw_fit(&self, center: Vec2, max_size: Vec2, color: Color) {
        let scale = (max_size.x / self.size.x).min(max_size.y / self.size.y);
        let size = self.size * scale;
        draw_texture_ex(
            &self.texture,
            center.x - size.x / 2.0,
            center.y - size.y / 2.0,
            color,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
    }
}

pub(crate) struct LineRes {
    color: Color,
    width: f32,
}

impl LineRes {
    pub fn draw_between(&self, from: Vec2, to: Vec2) {
        draw_line(from.x, from.y, to.x, to.y, self.width, self.color);
    }

    pub fn draw_icon(&self, from: Vec2, to: Vec2, width: f32) {
        draw_line(from.x, from.y, to.x, to.y, width, self.color);
    }
}

pub(crate) struct CircleRes {
    color: Color,
    radius: f32,
}

impl CircleRes {
    pub fn draw_at(&self, center: Vec2, scale: f32) {
        draw_circle(center.x, center.y, self.radius * scale, self.color);
    }

    pub fn draw_icon(&self, center: Vec2, radius: f32) {
        draw_circle(center.x, center.y, radius, self.color);
    }
}

enum Resource {
    Texture(TextureRes),
    Line(LineRes),
    Circle(CircleRes),
}

impl Resource {
    fn kind_name(&self) -> &'static str {
        match self {
            Resource::Texture(_) => "texture",
            Resource::Line(_) => "line",
            Resource::Circle(_) => "circle",
        }
    }
}

#[derive(Debug)]
pub(crate) enum ResourceError {
    Load(String),
    Duplicate(String),
    Missing(String),
    WrongKind {
        id: String,
        expected: &'static str,
        got: &'static str,
    },
}

impl fmt::Display for ResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResourceError::Load(msg) => write!(f, "failed to load resources: {msg}"),
            ResourceError::Duplicate(id) => write!(f, "duplicate resource id '{id}'"),
            ResourceError::Missing(id) => write!(f, "missing resource '{id}'"),
            ResourceError::WrongKind { id, expected, got } => {
                write!(f, "resource '{id}': expected {expected}, got {got}")
            }
        }
    }
}

impl std::error::Error for ResourceError {}

pub(crate) struct Resources {
    pub retort: TextureRes,
    pub string: LineRes,
    pub bob: CircleRes,
    pub pivot: CircleRes,
}

impl Resources {
    pub async fn load() -> Result<Self, ResourceError> {
        let raw = load_string("resources.json")
            .await
            .map_err(|e| ResourceError::Load(format!("resources.json: {e:?}")))?;
        let defs: Vec<ResourceDef> = serde_json::from_str(&raw)
            .map_err(|e| ResourceError::Load(format!("resources.json: {e}")))?;

        let mut items = HashMap::new();
        for def in defs {
            let id = def.id().to_string();
            let resource = match def {
                ResourceDef::Texture {
                    path,
                    filter,
                    size,
                    at,
                    snaps,
                    reposition_handle,
                    ..
                } => {
                    let texture = load_texture(&path)
                        .await
                        .map_err(|e| ResourceError::Load(format!("{path}: {e:?}")))?;
                    texture.set_filter(match filter {
                        FilterDef::Linear => FilterMode::Linear,
                        FilterDef::Nearest => FilterMode::Nearest,
                    });
                    let size = size.map(to_vec2).unwrap_or_else(|| {
                        vec2(texture.width(), texture.height()) * (TEXTURE_SCALE / 1000.0)
                    });
                    let at = to_vec2(at);
                    let reposition_handle = reposition_handle
                        .map(|loc| vec2(loc[0] * size.x + at.x, loc[1] * size.y + at.y));
                    Resource::Texture(TextureRes {
                        texture,
                        size,
                        at,
                        snaps: snaps.into_iter().map(|(k, v)| (k, to_vec2(v))).collect(),
                        reposition_handle,
                    })
                }
                ResourceDef::Line { color, width, .. } => Resource::Line(LineRes {
                    color: color.into(),
                    width,
                }),
                ResourceDef::Circle { color, radius, .. } => Resource::Circle(CircleRes {
                    color: color.into(),
                    radius,
                }),
            };

            if items.insert(id.clone(), resource).is_some() {
                return Err(ResourceError::Duplicate(id));
            }
        }

        Ok(Self {
            retort: take_texture(&mut items, "retort")?,
            string: take_line(&mut items, "string")?,
            bob: take_circle(&mut items, "bob")?,
            pivot: take_circle(&mut items, "pivot")?,
        })
    }
}

fn to_vec2(v: [f32; 2]) -> Vec2 {
    vec2(v[0], v[1])
}

fn take(
    items: &mut HashMap<String, Resource>,
    id: &str,
    expected: &'static str,
) -> Result<Resource, ResourceError> {
    let got = match items.get(id) {
        Some(res) => res.kind_name(),
        None => return Err(ResourceError::Missing(id.to_string())),
    };
    if got != expected {
        return Err(ResourceError::WrongKind {
            id: id.to_string(),
            expected,
            got,
        });
    }
    Ok(items.remove(id).expect("checked present above"))
}

fn take_texture(
    items: &mut HashMap<String, Resource>,
    id: &str,
) -> Result<TextureRes, ResourceError> {
    match take(items, id, "texture")? {
        Resource::Texture(res) => Ok(res),
        _ => unreachable!("take checked the kind"),
    }
}

fn take_line(items: &mut HashMap<String, Resource>, id: &str) -> Result<LineRes, ResourceError> {
    match take(items, id, "line")? {
        Resource::Line(res) => Ok(res),
        _ => unreachable!("take checked the kind"),
    }
}

fn take_circle(
    items: &mut HashMap<String, Resource>,
    id: &str,
) -> Result<CircleRes, ResourceError> {
    match take(items, id, "circle")? {
        Resource::Circle(res) => Ok(res),
        _ => unreachable!("take checked the kind"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_deserializes() {
        let defs: Vec<ResourceDef> =
            serde_json::from_str(include_str!("../assets/resources.json")).unwrap();
        let ids: Vec<&str> = defs.iter().map(ResourceDef::id).collect();
        assert_eq!(ids, ["retort", "string", "bob", "pivot"]);
        match defs.first() {
            Some(ResourceDef::Texture {
                reposition_handle, ..
            }) => assert_eq!(reposition_handle, &Some([0.5, 0.05])),
            _ => panic!("expected retort texture"),
        }
        assert!(matches!(defs.get(1), Some(ResourceDef::Line { .. })));
        assert!(matches!(defs.get(2), Some(ResourceDef::Circle { .. })));
        assert!(matches!(defs.get(3), Some(ResourceDef::Circle { .. })));
    }
}
