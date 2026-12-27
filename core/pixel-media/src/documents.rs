//! Stores layered documents (one per frame) inside a `.pixel` project.

use crate::images;
use pixel_core::{Error, Result};
use pixel_project::Project;
use pixel_renderer::{BlendMode, Document};
use serde::{Deserialize, Serialize};

const INDEX: &str = "documents.json";

#[derive(Serialize, Deserialize)]
struct LayerInfo {
    name: String,
    visible: bool,
    opacity: f32,
    #[serde(default)]
    blend: BlendMode,
    entry: String,
}

#[derive(Serialize, Deserialize)]
struct DocumentInfo {
    width: usize,
    height: usize,
    layers: Vec<LayerInfo>,
}

fn json_err(e: serde_json::Error) -> Error {
    Error::msg(format!("invalid project data: {e}"))
}

pub fn store(project: &mut Project, documents: &[&Document]) -> Result<()> {
    let mut index = Vec::new();
    for (d, doc) in documents.iter().enumerate() {
        let mut layers = Vec::new();
        for (l, layer) in doc.layers.iter().enumerate() {
            let entry = format!("documents/{d}/{l}.png");
            project
                .entries
                .insert(entry.clone(), images::encode_png(&layer.raster)?);
            layers.push(LayerInfo {
                name: layer.name.clone(),
                visible: layer.visible,
                opacity: layer.opacity,
                blend: layer.blend,
                entry,
            });
        }
        index.push(DocumentInfo {
            width: doc.width,
            height: doc.height,
            layers,
        });
    }
    let bytes = serde_json::to_vec_pretty(&index).map_err(json_err)?;
    project.entries.insert(INDEX.into(), bytes);
    Ok(())
}

pub fn restore(project: &Project) -> Result<Vec<Document>> {
    let bytes = project
        .entries
        .get(INDEX)
        .ok_or_else(|| Error::msg("the project has no drawing data"))?;
    let index: Vec<DocumentInfo> = serde_json::from_slice(bytes).map_err(json_err)?;
    let mut documents = Vec::new();
    for info in index {
        if info.layers.is_empty() {
            return Err(Error::msg("a document without layers"));
        }
        let mut doc = Document::new(info.width, info.height);
        for (i, l) in info.layers.into_iter().enumerate() {
            let data = project
                .entries
                .get(&l.entry)
                .ok_or_else(|| Error::msg(format!("missing layer {}", l.entry)))?;
            let raster = images::decode(data)?;
            if (raster.width, raster.height) != (doc.width, doc.height) {
                return Err(Error::msg("layer size does not match the canvas"));
            }
            if i > 0 {
                doc.add_layer("");
            }
            let layer = &mut doc.layers[i];
            layer.name = l.name;
            layer.visible = l.visible;
            layer.opacity = l.opacity.clamp(0.0, 1.0);
            layer.blend = l.blend;
            layer.raster = raster;
        }
        documents.push(doc);
    }
    if documents.is_empty() {
        return Err(Error::msg("the project has no documents"));
    }
    Ok(documents)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixel_renderer::Raster;

    #[test]
    fn documents_round_trip() {
        let mut doc = Document::new(4, 3);
        let top = doc.add_layer("ink");
        top.blend = BlendMode::Screen;
        top.opacity = 0.5;
        top.raster = Raster::filled(4, 3, [9, 8, 7, 255]);
        let mut project = Project::new("pixel-draw", "t");
        store(&mut project, &[&doc]).unwrap();
        let back = restore(&Project::from_bytes(&project.to_bytes().unwrap()).unwrap()).unwrap();
        assert_eq!(back[0].layers[1].raster, doc.layers[1].raster);
        assert_eq!(back[0].layers[1].blend, BlendMode::Screen);
        assert_eq!(back[0].layers[1].name, "ink");
    }
}
