//! Context-owned resources and render primitives for version-two desktop themes.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use eframe::egui;
use vgd::theme::{self, AssetPath, LoadedTheme, ThemeSource};

const MAX_IMAGE_DIMENSION: u32 = 8192;
const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    static TEST_TEXTURE_READS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn test_reset_texture_reads() {
    TEST_TEXTURE_READS.with(|reads| reads.borrow_mut().clear());
}

#[cfg(test)]
pub(crate) fn test_texture_reads(name: &str) -> usize {
    TEST_TEXTURE_READS.with(|reads| reads.borrow().iter().filter(|read| read.as_str() == name).count())
}

#[cfg(test)]
fn test_record_texture_read(name: &str) {
    TEST_TEXTURE_READS.with(|reads| reads.borrow_mut().push(name.to_owned()));
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct AssetKey {
    source: String,
    path: String,
    revision: u64,
    filter: bool,
}

/// Resource owner tied to one egui context. Preparation is transactional: failed assets
/// never replace the last known-good generation.
#[derive(Default)]
pub(crate) struct ThemeResources {
    source: Option<ThemeSource>,
    revision: u64,
    textures: HashMap<String, egui::TextureHandle>,
    asset_keys: HashMap<String, AssetKey>,
    window_background: Option<theme::WindowBackground>,
    font_regular: Option<Vec<u8>>,
    font_bold: Option<Vec<u8>>,
}

impl ThemeResources {
    #[cfg(test)]
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    #[cfg(test)]
    pub(crate) fn source(&self) -> Option<&ThemeSource> {
        self.source.as_ref()
    }

    /// Decode all explicitly selected v2 image assets before committing any of them.
    pub(crate) fn apply(
        &mut self,
        ctx: &egui::Context,
        loaded: &LoadedTheme,
        root: &std::path::Path,
        content_revision: u64,
    ) -> Result<bool, String> {
        let Some(v2) = loaded.theme.desktop_v2.as_ref() else {
            if self.source.as_ref() == Some(&loaded.source) && self.textures.is_empty() {
                return Ok(false);
            }
            self.source = Some(loaded.source.clone());
            self.textures.clear();
            self.asset_keys.clear();
            self.window_background = None;
            self.font_regular = None;
            self.font_bold = None;
            self.revision = content_revision;
            return Ok(true);
        };
        let filter_linear = v2
            .assets
            .as_ref()
            .and_then(|a| a.texture_filter)
            .map(|f| f == theme::TextureFilter::Linear)
            .unwrap_or(true);
        let fonts = v2.typography.as_ref();
        let staged_regular = fonts.and_then(|t| t.font_regular.as_ref())
            .map(|p| theme::read_asset_in(root, &loaded.source, p)).transpose()?;
        let staged_bold = fonts.and_then(|t| t.font_bold.as_ref())
            .map(|p| theme::read_asset_in(root, &loaded.source, p)).transpose()?;
        for bytes in staged_regular.iter().chain(staged_bold.iter()) {
            if bytes.len() > MAX_IMAGE_BYTES {
                return Err("theme font exceeds size limit".into());
            }
        }
        let mut paths: Vec<(&str, &AssetPath)> = Vec::new();
        let mut section_assets: Vec<_> = v2.assets.as_ref()
            .and_then(|assets| assets.section_mascots.as_ref())
            .into_iter().flat_map(|mascots| mascots.values())
            .collect();
        section_assets.sort_unstable_by_key(|path| path.as_str());
        section_assets.dedup_by_key(|path| path.as_str());
        let section_paths: Vec<_> = section_assets.into_iter()
            .map(|path| (format!("section:{}", path.as_str()), path))
            .collect();
        if !section_paths.is_empty() {
            paths.extend(section_paths.iter().map(|(slot, path)| (slot.as_str(), *path)));
            if let Some(path) = v2.surfaces.as_ref()
                .and_then(|s| s.container.as_ref())
                .and_then(|surface| surface.frame_9slice.as_ref())
                .and_then(|slice| slice.path.as_ref())
            {
                paths.push(("section_frame", path));
            }
        }
        let mut nav_assets: Vec<_> = v2.assets.as_ref()
            .and_then(|assets| assets.nav_icons.as_ref())
            .into_iter().flat_map(|icons| icons.values())
            .collect();
        nav_assets.sort_unstable_by_key(|path| path.as_str());
        nav_assets.dedup_by_key(|path| path.as_str());
        let nav_paths: Vec<_> = nav_assets.into_iter()
            .map(|path| (format!("nav:{}", path.as_str()), path))
            .collect();
        paths.extend(nav_paths.iter().map(|(slot, path)| (slot.as_str(), *path)));
        if let Some(bg) = v2.window_background.as_ref().and_then(|b| b.image.as_ref()) {
            if let Some(path) = bg.path.as_ref() {
                paths.push(("window_background", path));
            }
        }
        if let Some(assets) = &v2.assets {
            for (name, path) in [
                ("app_logo_override", assets.app_logo_override.as_ref()),
                ("header_mascot", assets.header_mascot.as_ref()),
                ("corner_ornament", assets.corner_ornament.as_ref()),
                ("divider_center_icon", assets.divider_center_icon.as_ref()),
                ("home_corner_sprite", assets.home_corner_sprite.as_ref().and_then(|sprite| sprite.path.as_ref())),
            ] {
                if let Some(path) = path {
                    paths.push((name, path));
                }
            }
        }
        for surface in v2
            .surfaces
            .iter()
            .flat_map(|s| [s.card.as_ref(), s.container.as_ref()].into_iter().flatten())
            .chain(v2.rows.iter().filter_map(|r| r.surface.as_ref()))
        {
            if let Some(slice) = surface.frame_9slice.as_ref() {
                if let Some(path) = slice.path.as_ref() {
                    paths.push(("frame_9slice", path));
                }
            }
        }

        let mut staged = HashMap::new();
        let mut keys = HashMap::new();
        for (name, path) in paths {
            let bytes = theme::read_asset_in(root, &loaded.source, path)?;
            let (image, dimensions) = decode_image(&bytes)?;
            if name == "section_frame" {
                let slice = v2.surfaces.as_ref().and_then(|s| s.container.as_ref())
                    .and_then(|surface| surface.frame_9slice.as_ref())
                    .ok_or_else(|| "invalid section frame selection".to_string())?;
                check_slice_dimensions(slice, dimensions)?;
            } else if name == "frame_9slice" {
                let slice = v2
                    .surfaces
                    .iter()
                    .flat_map(|s| [s.card.as_ref(), s.container.as_ref()].into_iter().flatten())
                    .chain(v2.rows.iter().filter_map(|r| r.surface.as_ref()))
                    .filter_map(|s| s.frame_9slice.as_ref())
                    .find(|s| s.path.as_ref() == Some(path))
                    .ok_or_else(|| "invalid nine-slice selection".to_string())?;
                check_slice_dimensions(slice, dimensions)?;
            }
            let revision = hash_bytes(&bytes) ^ content_revision;
            let key = AssetKey {
                source: source_id(&loaded.source),
                path: path.as_str().to_owned(),
                revision,
                filter: filter_linear,
            };
            let texture = if self.asset_keys.get(name) == Some(&key) {
                if let Some(existing) = self.textures.get(name) {
                    existing.clone()
                } else {
                    ctx.load_texture(
                        format!("theme:{name}:{}", revision),
                        image,
                        texture_options(filter_linear),
                    )
                }
            } else {
                ctx.load_texture(
                    format!("theme:{name}:{}", revision),
                    image,
                    texture_options(filter_linear),
                )
            };
            staged.insert(name.to_owned(), texture);
            keys.insert(name.to_owned(), key);
        }
        let changed = self.source.as_ref() != Some(&loaded.source)
            || self.revision != content_revision
            || self.asset_keys != keys;
        if changed {
            self.textures = staged;
            self.asset_keys = keys;
            self.source = Some(loaded.source.clone());
            self.revision = content_revision;
        }
        self.font_regular = staged_regular;
        self.font_bold = staged_bold;
        self.window_background = v2.window_background.clone();
        Ok(changed)
    }

    pub(crate) fn texture(&self, name: &str) -> Option<&egui::TextureHandle> {
        #[cfg(test)]
        test_record_texture_read(name);
        self.textures.get(name)
    }

    pub(crate) fn window_background(&self) -> Option<&theme::WindowBackground> {
        self.window_background.as_ref()
    }

    pub(crate) fn fonts(&self) -> (Option<&[u8]>, Option<&[u8]>) {
        (self.font_regular.as_deref(), self.font_bold.as_deref())
    }
}

fn check_slice_dimensions(slice: &theme::NineSlice, [width, height]: [u32; 2]) -> Result<(), String> {
    let [top, right, bottom, left] = slice.insets.unwrap_or_default();
    if u64::from(left) + u64::from(right) > u64::from(width)
        || u64::from(top) + u64::from(bottom) > u64::from(height)
    {
        return Err("nine-slice insets exceed image dimensions".into());
    }
    Ok(())
}

/// Snap a themed position to the physical-pixel grid. Stock themes should not call this.
pub(crate) fn snap_pos(ctx: &egui::Context, pos: egui::Pos2, enabled: bool) -> egui::Pos2 {
    snap_pos_at_scale(pos, ctx.pixels_per_point(), enabled)
}

fn snap_pos_at_scale(pos: egui::Pos2, physical_scale: f32, enabled: bool) -> egui::Pos2 {
    if !enabled {
        return pos;
    }
    let scale = physical_scale.max(f32::EPSILON);
    egui::pos2((pos.x * scale).round() / scale, (pos.y * scale).round() / scale)
}

pub(crate) fn snap_rect(ctx: &egui::Context, rect: egui::Rect, enabled: bool) -> egui::Rect {
    if !enabled { return rect; }
    egui::Rect::from_min_max(snap_pos(ctx, rect.min, true), snap_pos(ctx, rect.max, true))
}

pub(crate) fn paint_shadow(painter: &egui::Painter, rect: egui::Rect, shadow: &theme::Shadow, radius: f32) {
    let offset = shadow.offset.unwrap_or([0.0, 2.0]);
    let spread = shadow.spread.unwrap_or(0.0);
    let blur = shadow.blur.unwrap_or(8.0).max(0.0);
    let rgba = shadow.color.unwrap_or(theme::Rgba([0, 0, 0, 38]));
    let color = egui::Color32::from_rgba_unmultiplied(rgba.0[0], rgba.0[1], rgba.0[2], rgba.0[3]);
    let layers = blur.ceil().clamp(1.0, 16.0) as usize;
    for i in (0..layers).rev() {
        let t = (i + 1) as f32 / layers as f32;
        let r = rect.translate(egui::vec2(offset[0], offset[1])).expand(spread + blur * t);
        painter.rect_filled(r, (radius + spread + blur * t).max(0.0), color.gamma_multiply(1.0 / layers as f32));
    }
}

pub(crate) fn paint_surface(painter: &egui::Painter, rect: egui::Rect, fill: egui::Color32, surface: &theme::Surface, radius: f32) {
    let radius = match surface.corner_style.unwrap_or(theme::CornerStyle::Rounded) {
        theme::CornerStyle::Sharp | theme::CornerStyle::PixelStepped => 0.0,
        theme::CornerStyle::Rounded => surface.radius.unwrap_or(radius).max(0.0),
    };
    if let Some(shadow) = &surface.shadow { paint_shadow(painter, rect, shadow, radius); }
    if surface.corner_style == Some(theme::CornerStyle::PixelStepped) {
        painter.add(egui::Shape::convex_polygon(stepped_corners(rect, radius.max(4.0)), fill, egui::Stroke::NONE));
    } else {
        painter.rect_filled(rect, radius, fill);
    }
}

fn stepped_corners(r: egui::Rect, step: f32) -> Vec<egui::Pos2> {
    let s = step.max(1.0).min(r.width().min(r.height()) / 4.0);
    vec![egui::pos2(r.left()+s,r.top()),egui::pos2(r.right()-s,r.top()),
        egui::pos2(r.right()-s,r.top()+s),egui::pos2(r.right(),r.top()+s),
        egui::pos2(r.right(),r.bottom()-s),egui::pos2(r.right()-s,r.bottom()-s),
        egui::pos2(r.right()-s,r.bottom()),egui::pos2(r.left()+s,r.bottom()),
        egui::pos2(r.left()+s,r.bottom()-s),egui::pos2(r.left(),r.bottom()-s),
        egui::pos2(r.left(),r.top()+s),egui::pos2(r.left()+s,r.top()+s)]
}

/// Paint a prepared package texture as a nine-slice. Insets are [top, right, bottom, left].
pub(crate) fn paint_nine_slice(
    painter: &egui::Painter,
    rect: egui::Rect,
    texture: &egui::TextureHandle,
    insets: [u32; 4],
    scale: f32,
    enabled_snap: bool,
) {
    let shape = nine_slice_shape(painter.ctx(), rect, texture, insets, scale, enabled_snap);
    painter.add(shape);
}

pub(crate) fn nine_slice_shape(
    ctx: &egui::Context,
    rect: egui::Rect,
    texture: &egui::TextureHandle,
    insets: [u32; 4],
    scale: f32,
    enabled_snap: bool,
) -> egui::Shape {
    let [top, right, bottom, left] = insets;
    let [sw, sh] = texture.size();
    if sw == 0 || sh == 0 || !rect.is_positive() { return egui::Shape::Noop; }
    let (mut l, mut r, mut t, mut b) = (left as f32 * scale, right as f32 * scale, top as f32 * scale, bottom as f32 * scale);
    let shrink_x = (rect.width() / (l + r).max(f32::EPSILON)).min(1.0);
    let shrink_y = (rect.height() / (t + b).max(f32::EPSILON)).min(1.0);
    l *= shrink_x; r *= shrink_x; t *= shrink_y; b *= shrink_y;
    let xs = [rect.left(), rect.left()+l, rect.right()-r, rect.right()];
    let ys = [rect.top(), rect.top()+t, rect.bottom()-b, rect.bottom()];
    let us = [0.0, left as f32/sw as f32, 1.0-right as f32/sw as f32, 1.0];
    let vs = [0.0, top as f32/sh as f32, 1.0-bottom as f32/sh as f32, 1.0];
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for y in 0..3 {
        for x in 0..3 {
            let i = mesh.vertices.len() as u32;
            let mut p = [egui::pos2(xs[x],ys[y]),egui::pos2(xs[x+1],ys[y]),egui::pos2(xs[x+1],ys[y+1]),egui::pos2(xs[x],ys[y+1])];
            if enabled_snap {
                for point in &mut p {
                    let scale = ctx.pixels_per_point().max(f32::EPSILON);
                    point.x = (point.x*scale).round()/scale;
                    point.y = (point.y*scale).round()/scale;
                }
            }
            let uv = [egui::pos2(us[x],vs[y]),egui::pos2(us[x+1],vs[y]),egui::pos2(us[x+1],vs[y+1]),egui::pos2(us[x],vs[y+1])];
            for j in 0..4 { mesh.vertices.push(egui::epaint::Vertex { pos:p[j], uv:uv[j], color:egui::Color32::WHITE }); }
            mesh.add_triangle(i,i+1,i+2); mesh.add_triangle(i,i+2,i+3);
        }
    }
    egui::Shape::mesh(mesh)
}

/// Unicode casing for localized display labels only; never apply to stored values.
pub(crate) fn apply_text_case(text: &str, mode: Option<theme::TextCase>) -> String {
    match mode {
        None | Some(theme::TextCase::Preserve) => text.to_owned(),
        Some(theme::TextCase::Lowercase) => text.to_lowercase(),
        Some(theme::TextCase::Sentence) => {
            let mut out = String::with_capacity(text.len());
            let mut changed = false;
            for c in text.chars() {
                if !changed && c.is_alphabetic() && c.to_lowercase().ne(c.to_uppercase()) {
                    out.extend(c.to_uppercase());
                    changed = true;
                } else { out.push(c); }
            }
            out
        }
    }
}

fn texture_options(linear: bool) -> egui::TextureOptions {
    let filter = if linear {
        egui::TextureFilter::Linear
    } else {
        egui::TextureFilter::Nearest
    };
    egui::TextureOptions {
        magnification: filter,
        minification: filter,
        ..Default::default()
    }
}

fn decode_image(bytes: &[u8]) -> Result<(egui::ColorImage, [u32; 2]), String> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("theme image exceeds size limit".into());
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let dimensions = reader.into_dimensions().map_err(|e| e.to_string())?;
    if dimensions.0 == 0
        || dimensions.1 == 0
        || dimensions.0 > MAX_IMAGE_DIMENSION
        || dimensions.1 > MAX_IMAGE_DIMENSION
    {
        return Err("theme image dimensions are invalid or exceed limit".into());
    }
    let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Ok((
        egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
        [dimensions.0, dimensions.1],
    ))
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn source_id(source: &ThemeSource) -> String {
    match source {
        ThemeSource::Builtin { key } => format!("builtin:{key}"),
        ThemeSource::File { stem } => format!("file:{stem}"),
        ThemeSource::Package { dirname } => format!("pack:{dirname}"),
    }
}

/// Paint a stop-banded gradient. Bands are projected along the requested direction,
/// so a three-stop gradient retains its middle stop at every angle.
pub(crate) fn paint_gradient(
    painter: &egui::Painter,
    rect: egui::Rect,
    colors: &[egui::Color32],
    angle_deg: f32,
) {
    for mesh in gradient_meshes(rect, colors, angle_deg) {
        painter.add(egui::Shape::mesh(mesh));
    }
}

fn gradient_meshes(
    rect: egui::Rect,
    colors: &[egui::Color32],
    angle_deg: f32,
) -> Vec<egui::Mesh> {
    if colors.is_empty() || rect.is_positive() == false {
        return Vec::new();
    }
    if colors.len() == 1 {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(rect.left_top(), colors[0]);
        mesh.colored_vertex(rect.right_top(), colors[0]);
        mesh.colored_vertex(rect.right_bottom(), colors[0]);
        mesh.colored_vertex(rect.left_bottom(), colors[0]);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        return vec![mesh];
    }
    let angle = angle_deg.to_radians();
    let direction = egui::vec2(angle.cos(), angle.sin());
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    let (min, max) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
        let projection = p.to_vec2().dot(direction);
        (lo.min(projection), hi.max(projection))
    });
    let bands = (colors.len() - 1).max(1);
    let mut meshes = Vec::new();
    for band in 0..bands {
        let a = band as f32 / bands as f32;
        let b = (band + 1) as f32 / bands as f32;
        let lo = egui::lerp(min..=max, a);
        let hi = egui::lerp(min..=max, b);
        let poly = clip_projection(&corners, direction, lo, hi);
        if poly.len() < 3 {
            continue;
        }
        let c0 = colors[band];
        let c1 = colors[(band + 1).min(colors.len() - 1)];
        let mut mesh = egui::Mesh::default();
        for p in &poly {
            let t = ((p.to_vec2().dot(direction) - lo) / (hi - lo).max(f32::EPSILON))
                .clamp(0.0, 1.0);
            mesh.colored_vertex(*p, c0.lerp_to_gamma(c1, t));
        }
        for i in 1..poly.len() - 1 {
            mesh.add_triangle(0, i as u32, (i + 1) as u32);
        }
        meshes.push(mesh);
    }
    meshes
}

fn clip_projection(points: &[egui::Pos2], dir: egui::Vec2, lo: f32, hi: f32) -> Vec<egui::Pos2> {
    let clip = |input: Vec<egui::Pos2>, threshold: f32, keep_greater: bool| {
        let mut out = Vec::new();
        for i in 0..input.len() {
            let a = input[i];
            let b = input[(i + 1) % input.len()];
            let pa = a.to_vec2().dot(dir);
            let pb = b.to_vec2().dot(dir);
            let ina = if keep_greater { pa >= threshold } else { pa <= threshold };
            let inb = if keep_greater { pb >= threshold } else { pb <= threshold };
            if ina {
                out.push(a);
            }
            if ina != inb {
                let t = (threshold - pa) / (pb - pa);
                out.push(a.lerp(b, t));
            }
        }
        out
    };
    clip(clip(points.to_vec(), lo, true), hi, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_v2_render_gradient_keeps_middle_stop_at_oblique_angle() {
        let meshes = gradient_meshes(
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 50.0)),
            &[egui::Color32::BLACK, egui::Color32::GREEN, egui::Color32::WHITE],
            37.0,
        );
        assert!(meshes.len() >= 2);
        assert!(meshes.iter().any(|mesh| mesh.indices.len() >= 6));
        assert!(meshes.iter().flat_map(|mesh| &mesh.vertices).any(|v| v.color == egui::Color32::GREEN));
    }

    #[test]
    fn theme_v2_render_text_case_is_not_applied_to_user_data() {
        let user_data = "HTTPS://example.test/Путь";
        assert_eq!(user_data, "HTTPS://example.test/Путь");
        assert_eq!("hello".to_uppercase(), "HELLO");
    }

    #[test]
    fn theme_v2_render_asset_manager_starts_empty() {
        let resources = ThemeResources::default();
        assert_eq!(resources.revision(), 0);
        assert!(resources.source().is_none());
    }

    #[test]
    fn theme_v2_render_fonts_revision_and_snap_are_physical_pixel_based() {
        assert_ne!(hash_bytes(b"font A"), hash_bytes(b"font B"));
        assert_eq!(source_id(&ThemeSource::Package { dirname: "a".into() }), "pack:a");
        assert_ne!(source_id(&ThemeSource::Package { dirname: "a".into() }), source_id(&ThemeSource::Package { dirname: "b".into() }));
        assert_eq!(snap_pos_at_scale(egui::pos2(1.1, 2.2), 1.25, true), egui::pos2(0.8, 2.4));
        assert_eq!(snap_pos_at_scale(egui::pos2(1.1, 2.2), 1.25, false), egui::pos2(1.1, 2.2));
    }

    #[test]
    fn theme_v2_render_surfaces_nine_slice_casing_and_corners() {
        let ctx = egui::Context::default();
        let texture = ctx.load_texture(
            "nine-slice-test",
            egui::ColorImage::new([12, 10], vec![egui::Color32::WHITE; 120]),
            egui::TextureOptions::NEAREST,
        );
        for dpi in [1.0, 1.25, 2.0] {
            ctx.set_zoom_factor(dpi);
            for rect in [
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(60.0, 40.0)),
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(2.0, 1.0)),
            ] {
                paint_nine_slice(&ctx.layer_painter(egui::LayerId::background()), rect, &texture, [2, 4, 3, 1], 1.0, true);
            }
        }
        assert_eq!(apply_text_case("  hello WORLD", Some(theme::TextCase::Sentence)), "  Hello WORLD");
        assert_eq!(apply_text_case("ПРИВЕТ Мир", Some(theme::TextCase::Lowercase)), "привет мир");
        assert_eq!(apply_text_case("ПРИВЕТ", None), "ПРИВЕТ");
        assert_eq!(apply_text_case("https://example.test/Путь", Some(theme::TextCase::Sentence)), "Https://example.test/Путь");
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(40.0, 20.0));
        assert_eq!(stepped_corners(rect, 4.0).len(), 12);
        let sharp = theme::Surface { corner_style: Some(theme::CornerStyle::Sharp), ..Default::default() };
        assert_eq!(sharp.corner_style, Some(theme::CornerStyle::Sharp));
    }

    fn run_empty_frame(ctx: &egui::Context) {
        let mut output = ctx.run_pass(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
    }

    #[test]
    fn theme_v2_render_fonts_roundtrip_restores_builtin() {
        let builtin_key = "dark";
        let builtin = theme::dark();

        let defaults = egui::FontDefinitions::default();
        let font_a = defaults
            .font_data
            .get("Ubuntu-Light")
            .expect("bundled Ubuntu-Light font")
            .bytes()
            .to_vec();
        let font_b = defaults
            .font_data
            .get("Hack")
            .expect("bundled Hack font")
            .bytes()
            .to_vec();
        assert!(!font_a.is_empty());
        assert!(!font_b.is_empty());
        assert_ne!(font_a, font_b, "test fonts must have different bytes");

        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "vgd-theme-v2-render-fonts-{}-{unique}",
            std::process::id()
        ));
        let themes_dir = root.join("themes");
        let pack_a_dirname = "render_fonts_a";
        let pack_b_dirname = "render_fonts_b";
        let asset_name = "font.ttf";
        for (dirname, bytes) in [(pack_a_dirname, &font_a), (pack_b_dirname, &font_b)] {
            let assets = themes_dir.join(dirname).join("assets");
            std::fs::create_dir_all(&assets).unwrap();
            std::fs::write(assets.join(asset_name), bytes).unwrap();
        }

        let initialized = vgd::appinfo::init(vgd::appinfo::Paths {
            data_dir: Some(root.clone()),
            ..Default::default()
        });
        assert!(initialized, "tests require an isolated data directory");
        assert_eq!(vgd::appinfo::data_dir(), root);
        assert_eq!(vgd::theme::dir(), themes_dir);

        let ctx = egui::Context::default();
        run_empty_frame(&ctx);
        let active_fonts = |ctx: &egui::Context| ctx.fonts(|fonts| fonts.definitions().clone());
        let custom_font = |defs: &egui::FontDefinitions| {
            defs.font_data
                .get("theme_regular")
                .map(|font| font.bytes().to_vec())
        };

        crate::apply_theme(&ctx, builtin_key, &builtin);
        run_empty_frame(&ctx);
        run_empty_frame(&ctx);
        let initial: egui::FontDefinitions = active_fonts(&ctx);
        assert_eq!(custom_font(&initial), None);
        assert!(!initial.families.is_empty());
        assert!(!initial.font_data.is_empty());

        let mut pack_theme = builtin.clone();
        pack_theme.desktop_v2 = Some(theme::DesktopThemeV2 {
            typography: Some(theme::Typography {
                font_regular: Some(theme::AssetPath::new(asset_name)),
                ..Default::default()
            }),
            ..Default::default()
        });

        let pack_a_key = format!("{}{pack_a_dirname}", theme::PACK_PREFIX);
        crate::apply_theme(&ctx, &pack_a_key, &pack_theme);
        run_empty_frame(&ctx);
        run_empty_frame(&ctx);
        let pack_a: egui::FontDefinitions = active_fonts(&ctx);
        assert_eq!(custom_font(&pack_a), Some(font_a.clone()));
        assert!(pack_a.font_data.contains_key("theme_regular"));
        assert!(
            pack_a
                .families
                .values()
                .any(|family| family.iter().any(|name| name == "theme_regular")),
            "pack A custom font must be in an active family"
        );
        assert_ne!(pack_a, initial, "pack A must not be a no-op");
        assert_ne!(custom_font(&pack_a), custom_font(&initial));

        let pack_b_key = format!("{}{pack_b_dirname}", theme::PACK_PREFIX);
        crate::apply_theme(&ctx, &pack_b_key, &pack_theme);
        run_empty_frame(&ctx);
        run_empty_frame(&ctx);
        let pack_b: egui::FontDefinitions = active_fonts(&ctx);
        assert_eq!(custom_font(&pack_b), Some(font_b.clone()));
        assert_ne!(pack_b, pack_a, "pack B must not reuse pack A fonts");
        assert_ne!(custom_font(&pack_b), custom_font(&pack_a));
        assert_eq!(
            custom_font(&pack_b).as_deref(),
            Some(font_b.as_slice()),
            "identical relative filenames must follow changed resource bytes"
        );

        crate::apply_theme(&ctx, builtin_key, &builtin);
        run_empty_frame(&ctx);
        run_empty_frame(&ctx);
        let restored: egui::FontDefinitions = active_fonts(&ctx);
        assert_eq!(custom_font(&restored), None);
        // `FontDefinitions::PartialEq` checks families/fallback order, all font data,
        // per-font tweaks (including scale), face indices, and family mappings 1:1.
        assert_eq!(restored.families, initial.families);
        assert_eq!(restored.font_data, initial.font_data);
        assert_eq!(restored, initial, "builtin round trip must restore every detail");
    }

    #[test]
    fn theme_v2_render_surfaces_nineslice_seam_and_uv() {
        let ctx = egui::Context::default();
        let source_size = [12_usize, 10_usize];
        let insets = [2_u32, 4, 3, 1]; // asymmetric [top, right, bottom, left]
        let [top, right, bottom, left] = insets;
        assert!(top != right && top != bottom && top != left);
        assert!(right != bottom && right != left && bottom != left);
        assert!(u64::from(left) + u64::from(right) <= source_size[0] as u64);
        assert!(u64::from(top) + u64::from(bottom) <= source_size[1] as u64);

        let texture = ctx.load_texture(
            "nine-slice-seam-and-uv",
            egui::ColorImage::new(source_size, vec![egui::Color32::WHITE; 120]),
            egui::TextureOptions::NEAREST,
        );
        let scale = 1.0_f32;
        let origin = egui::pos2(3.3, 7.7);
        let normal_rect = egui::Rect::from_min_size(origin, egui::vec2(60.0, 40.0));
        let tight_rect = egui::Rect::from_min_size(origin, egui::vec2(2.0, 1.0));
        let cases = [(normal_rect, false), (tight_rect, true)];

        let sw = source_size[0] as f32;
        let sh = source_size[1] as f32;
        let us = [0.0, left as f32 / sw, 1.0 - right as f32 / sw, 1.0];
        let vs = [0.0, top as f32 / sh, 1.0 - bottom as f32 / sh, 1.0];
        let snap = |p: egui::Pos2, dpi: f32| snap_pos_at_scale(p, dpi, true);
        let physical = |value: f32, dpi: f32| (value * dpi).round() as i32;
        let physical_pos = |p: egui::Pos2, dpi: f32| [physical(p.x, dpi), physical(p.y, dpi)];
        let assert_snapped = |p: egui::Pos2, dpi: f32, context: &str| {
            let physical_x = p.x * dpi;
            let physical_y = p.y * dpi;
            assert!(physical_x.is_finite() && physical_y.is_finite(), "{context}");
            assert!((physical_x - physical_x.round()).abs() < 1e-4, "{context}: x={p:?}");
            assert!((physical_y - physical_y.round()).abs() < 1e-4, "{context}: y={p:?}");
        };

        for dpi in [1.0_f32, 1.25, 2.0] {
            ctx.set_pixels_per_point(dpi);
            for (rect, is_tight) in cases {
                let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
                    let painter = ctx.layer_painter(egui::LayerId::background());
                    paint_nine_slice(&painter, rect, &texture, insets, scale, true);
                });
                output.textures_delta.clear();
                assert_eq!(ctx.pixels_per_point(), dpi, "active DPI");
                let mut matching_meshes = output.shapes.iter().filter_map(|painted| match &painted.shape {
                    egui::Shape::Mesh(mesh) if mesh.texture_id == texture.id() => Some(mesh.clone()),
                    _ => None,
                });
                let mesh_arc = matching_meshes
                    .next()
                    .expect("nine-slice must emit a textured mesh");
                assert!(matching_meshes.next().is_none(), "exactly one nine-slice mesh");
                let mesh = mesh_arc.as_ref();
                let context = format!("dpi={dpi} rect={rect:?}");
                assert_eq!(mesh.vertices.len(), 36, "{context}");
                let mut expected_indices = Vec::new();
                for cell in 0..9_u32 {
                    let i = cell * 4;
                    expected_indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
                }
                assert_eq!(mesh.indices, expected_indices, "{context}: cell triangles");

                let vertex = |y: usize, x: usize, j: usize| mesh.vertices[(y * 3 + x) * 4 + j];
                let mut cell_area_px = 0_i32;
                for y in 0..3 {
                    for x in 0..3 {
                        let cell_context = format!("{context} cell=({x},{y})");
                        let p0 = vertex(y, x, 0);
                        let p1 = vertex(y, x, 1);
                        let p2 = vertex(y, x, 2);
                        let p3 = vertex(y, x, 3);

                        let width = p1.pos.x - p0.pos.x;
                        let height = p3.pos.y - p0.pos.y;
                        assert!(width.is_finite() && width >= 0.0, "{cell_context}: width={width}");
                        assert!(height.is_finite() && height >= 0.0, "{cell_context}: height={height}");
                        assert!(p0.pos.x.is_finite() && p0.pos.y.is_finite(), "{cell_context}");
                        assert_eq!(p0.pos.x, p3.pos.x, "{cell_context}: left edge");
                        assert_eq!(p1.pos.x, p2.pos.x, "{cell_context}: right edge");
                        assert_eq!(p0.pos.y, p1.pos.y, "{cell_context}: top edge");
                        assert_eq!(p2.pos.y, p3.pos.y, "{cell_context}: bottom edge");

                        let u0 = us[x];
                        let u1 = us[x + 1];
                        let v0 = vs[y];
                        let v1 = vs[y + 1];
                        let expected_uv = [
                            egui::pos2(u0, v0),
                            egui::pos2(u1, v0),
                            egui::pos2(u1, v1),
                            egui::pos2(u0, v1),
                        ];
                        let actual_uv = [p0.uv, p1.uv, p2.uv, p3.uv];
                        assert_eq!(actual_uv, expected_uv, "{cell_context}: source UVs");
                        assert!(u0 <= u1 && v0 <= v1, "{cell_context}: non-inverted UVs");

                        for p in [p0, p1, p2, p3] {
                            assert_snapped(p.pos, dpi, &cell_context);
                        }
                        let [left_px, top_px] = physical_pos(p0.pos, dpi);
                        let [right_px, _] = physical_pos(p1.pos, dpi);
                        let [_, bottom_px] = physical_pos(p3.pos, dpi);
                        let width_px = right_px - left_px;
                        let height_px = bottom_px - top_px;
                        assert!(width_px >= 0, "{cell_context}: physical width");
                        assert!(height_px >= 0, "{cell_context}: physical height");
                        cell_area_px += width_px * height_px;

                        if x + 1 < 3 {
                            let right = vertex(y, x + 1, 0);
                            let right_lower = vertex(y, x + 1, 3);
                            assert_eq!(p1.pos, right.pos, "{cell_context}: right seam position");
                            assert_eq!(p1.uv, right.uv, "{cell_context}: right seam UV");
                            assert_eq!(p2.pos, right_lower.pos, "{cell_context}: right lower seam position");
                            assert_eq!(p2.uv, right_lower.uv, "{cell_context}: right lower seam UV");
                        }
                        if y + 1 < 3 {
                            let below = vertex(y + 1, x, 0);
                            let below_right = vertex(y + 1, x, 1);
                            assert_eq!(p3.pos, below.pos, "{cell_context}: bottom seam position");
                            assert_eq!(p3.uv, below.uv, "{cell_context}: bottom seam UV");
                            assert_eq!(p2.pos, below_right.pos, "{cell_context}: bottom right seam position");
                            assert_eq!(p2.uv, below_right.uv, "{cell_context}: bottom right seam UV");
                        }
                    }
                }

                let mut xs_px = [0_i32; 4];
                let mut ys_px = [0_i32; 4];
                for i in 0..3 {
                    xs_px[i] = physical(vertex(0, i, 0).pos.x, dpi);
                    ys_px[i] = physical(vertex(i, 0, 0).pos.y, dpi);
                }
                xs_px[3] = physical(vertex(0, 2, 1).pos.x, dpi);
                ys_px[3] = physical(vertex(2, 0, 3).pos.y, dpi);
                assert!(xs_px.windows(2).all(|w| w[0] <= w[1]), "{context}: ordered X boundaries {xs_px:?}");
                assert!(ys_px.windows(2).all(|w| w[0] <= w[1]), "{context}: ordered Y boundaries {ys_px:?}");

                let snapped_min = snap(rect.min, dpi);
                let snapped_max = snap(rect.max, dpi);
                let snapped_min_px = physical_pos(snapped_min, dpi);
                let snapped_max_px = physical_pos(snapped_max, dpi);
                let output_min = vertex(0, 0, 0).pos;
                let output_max = vertex(2, 2, 2).pos;
                assert_eq!(output_min, snapped_min, "{context}: snapped destination min");
                assert_eq!(output_max, snapped_max, "{context}: snapped destination max");
                assert_eq!([xs_px[0], ys_px[0]], snapped_min_px, "{context}: physical destination min");
                assert_eq!([xs_px[3], ys_px[3]], snapped_max_px, "{context}: physical destination max");
                let total_area_px = (xs_px[3] - xs_px[0]) * (ys_px[3] - ys_px[0]);
                assert!(total_area_px >= 0, "{context}: nonnegative destination");
                assert_eq!(cell_area_px, total_area_px, "{context}: no physical gaps or overlap");

                if is_tight {
                    assert!(
                        xs_px[1] == xs_px[2] && ys_px[1] == ys_px[2],
                        "{context}: tight rect must have collapsed center; xs={xs_px:?} ys={ys_px:?}"
                    );
                    let center = vertex(1, 1, 0).pos;
                    assert_eq!(vertex(1, 1, 1).pos, center, "{context}: collapsed center right");
                    assert_eq!(vertex(1, 1, 2).pos, center, "{context}: collapsed center bottom right");
                    assert_eq!(vertex(1, 1, 3).pos, center, "{context}: collapsed center bottom");
                }
            }
        }
    }
}
