//! Strict metadata for one external, single-image TSX atlas.

use std::{collections::HashSet, fmt, str};

use quick_xml::{Reader, XmlVersion, events::Event};

use crate::scenario_path::ScenarioRelativePath;

/// Validated external image metadata for the M4 single-atlas TSX profile.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TsxTilesetMetadata {
    tile_width: u32,
    tile_height: u32,
    columns: u32,
    tile_count: u32,
    image: TsxImageMetadata,
    animations: Vec<TsxTileAnimation>,
}

impl TsxTilesetMetadata {
    pub const fn tile_width(&self) -> u32 {
        self.tile_width
    }

    pub const fn tile_height(&self) -> u32 {
        self.tile_height
    }

    pub const fn columns(&self) -> u32 {
        self.columns
    }

    pub const fn tile_count(&self) -> u32 {
        self.tile_count
    }

    pub const fn image(&self) -> &TsxImageMetadata {
        &self.image
    }

    pub fn animations(&self) -> &[TsxTileAnimation] {
        &self.animations
    }
}

/// One tileset-local animation, attached to the tile identified by `tile_id`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TsxTileAnimation {
    required_flags: Vec<String>,
    tile_id: u32,
    frames: Vec<TsxAnimationFrame>,
}

impl TsxTileAnimation {
    /// Map tiles show their unanimated base image until all these flags are set.
    pub fn map_tile_at(&self, elapsed_ms: u128, mut active: impl FnMut(&str) -> bool) -> u32 {
        if !self.required_flags.iter().all(|flag| active(flag)) {
            return self.tile_id;
        }
        // The parser requires at least one frame and strictly positive durations.
        let period: u128 = self
            .frames
            .iter()
            .map(|frame| u128::from(frame.duration_ms))
            .sum();
        let mut phase = elapsed_ms % period;
        for frame in &self.frames {
            let length = u128::from(frame.duration_ms);
            if phase < length {
                return frame.tile_id;
            }
            phase -= length;
        }
        self.tile_id
    }

    pub const fn tile_id(&self) -> u32 {
        self.tile_id
    }

    pub fn frames(&self) -> &[TsxAnimationFrame] {
        &self.frames
    }
}

/// One ordered TSX animation frame using a tileset-local tile ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TsxAnimationFrame {
    tile_id: u32,
    duration_ms: u32,
}

impl TsxAnimationFrame {
    pub const fn tile_id(self) -> u32 {
        self.tile_id
    }

    pub const fn duration_ms(self) -> u32 {
        self.duration_ms
    }
}

/// One safely resolved external atlas image.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TsxImageMetadata {
    source: ScenarioRelativePath,
    width: u32,
    height: u32,
}

impl TsxImageMetadata {
    pub const fn source(&self) -> &ScenarioRelativePath {
        &self.source
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }
}

/// A location-safe TSX metadata failure. Byte offsets are relative to the supplied XML.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TsxMetadataError {
    offset: u64,
    detail: String,
}

impl TsxMetadataError {
    fn new(offset: u64, detail: impl Into<String>) -> Self {
        Self {
            offset,
            detail: detail.into(),
        }
    }

    #[cfg(test)]
    fn offset(&self) -> u64 {
        self.offset
    }
}

impl fmt::Display for TsxMetadataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "TSX metadata at byte {}: {}",
            self.offset, self.detail
        )
    }
}

impl std::error::Error for TsxMetadataError {}

/// Parses a complete external TSX atlas document owned by `logical_tsx_path`.
pub fn parse_tsx_tileset_metadata(
    xml: &str,
    logical_tsx_path: &ScenarioRelativePath,
) -> Result<TsxTilesetMetadata, TsxMetadataError> {
    if !logical_tsx_path.as_str().ends_with(".tsx") {
        return Err(TsxMetadataError::new(
            0,
            "logical owner path must identify a `.tsx` file",
        ));
    }
    let mut reader = Reader::from_str(xml);
    let (root, root_offset, root_is_empty) = read_root(&mut reader)?;
    if root.name().as_ref() != b"tileset" {
        return Err(TsxMetadataError::new(
            root_offset,
            "root element must be `tileset`",
        ));
    }
    let (tile_width, tile_height, columns, tile_count) =
        parse_tileset_attributes(&reader, &root, root_offset)?;
    if columns > tile_count {
        return Err(TsxMetadataError::new(
            root_offset,
            "`columns` must not exceed `tilecount`",
        ));
    }
    if root_is_empty {
        require_document_end(&mut reader)?;
        return Err(TsxMetadataError::new(
            root_offset,
            "missing required root-level `image` element",
        ));
    }

    let mut image = None;
    let mut animations = Vec::new();
    let mut seen_tile_ids = HashSet::new();
    let mut depth = 1_u32;
    loop {
        let offset = reader.buffer_position();
        match reader
            .read_event()
            .map_err(|error| TsxMetadataError::new(offset, format!("malformed XML: {error}")))?
        {
            Event::Start(element) => {
                if element.name().as_ref() == b"property" {
                    return Err(custom_property_error(&reader, &element, offset));
                }
                if element.name().as_ref() == b"image" {
                    if depth != 1 {
                        return Err(TsxMetadataError::new(
                            offset,
                            "`image` must be a direct child of `tileset`",
                        ));
                    }
                    return Err(TsxMetadataError::new(
                        offset,
                        "root-level `image` must be an empty element",
                    ));
                }
                if element.name().as_ref() == b"tile" && depth == 1 {
                    let (tile_id, animation) =
                        parse_tile(&mut reader, &element, offset, tile_count)?;
                    if !seen_tile_ids.insert(tile_id) {
                        return Err(TsxMetadataError::new(
                            offset,
                            format!("duplicate tile definition for id {tile_id}"),
                        ));
                    }
                    if let Some(animation) = animation {
                        animations.push(animation);
                    }
                    continue;
                }
                if matches!(element.name().as_ref(), b"animation" | b"frame") {
                    return Err(animation_location_error(element.name().as_ref(), offset));
                }
                depth += 1;
            }
            Event::Empty(element) if element.name().as_ref() == b"image" => {
                if depth != 1 {
                    return Err(TsxMetadataError::new(
                        offset,
                        "`image` must be a direct child of `tileset`",
                    ));
                }
                if image.is_some() {
                    return Err(TsxMetadataError::new(
                        offset,
                        "multiple root-level `image` elements are unsupported",
                    ));
                }
                image = Some(parse_image_attributes(
                    &reader,
                    &element,
                    offset,
                    logical_tsx_path,
                )?);
            }
            Event::Empty(element) if element.name().as_ref() == b"tile" => {
                if depth != 1 {
                    return Err(TsxMetadataError::new(
                        offset,
                        "`tile` must be a direct child of `tileset`",
                    ));
                }
                let tile_id = parse_tile_id(&reader, &element, offset, tile_count)?;
                if !seen_tile_ids.insert(tile_id) {
                    return Err(TsxMetadataError::new(
                        offset,
                        format!("duplicate tile definition for id {tile_id}"),
                    ));
                }
            }
            Event::Empty(element) if matches!(element.name().as_ref(), b"animation" | b"frame") => {
                return Err(animation_location_error(element.name().as_ref(), offset));
            }
            Event::Empty(element) if element.name().as_ref() == b"property" => {
                return Err(custom_property_error(&reader, &element, offset));
            }
            Event::Empty(_) => {}
            Event::End(_) if depth == 1 => {
                require_document_end(&mut reader)?;
                let image = image.ok_or_else(|| {
                    TsxMetadataError::new(offset, "missing required root-level `image` element")
                })?;
                validate_atlas_geometry(
                    tile_width,
                    tile_height,
                    columns,
                    tile_count,
                    &image,
                    root_offset,
                )?;
                return Ok(TsxTilesetMetadata {
                    tile_width,
                    tile_height,
                    columns,
                    tile_count,
                    image,
                    animations,
                });
            }
            Event::End(_) => depth -= 1,
            Event::Eof => {
                return Err(TsxMetadataError::new(
                    offset,
                    "unexpected end of XML before `tileset` closed",
                ));
            }
            _ => {}
        }
    }
}

/// Tile sheets carry no custom properties: sorting, collision and object grouping come from map
/// layers, never from hidden per-tile values.
fn custom_property_error(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
) -> TsxMetadataError {
    let name = collect_attributes(reader, element, offset)
        .ok()
        .and_then(|attributes| attributes.get("name").cloned())
        .unwrap_or_default();
    TsxMetadataError::new(
        offset,
        format!("tile sheets may not carry custom properties; found `{name}`"),
    )
}

fn parse_tile(
    reader: &mut Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
    tile_count: u32,
) -> Result<(u32, Option<TsxTileAnimation>), TsxMetadataError> {
    // Keep structural errors inside the tile more specific than an attribute
    // error on the containing tile (for example, a nested atlas image).
    let tile_id = parse_tile_id(reader, element, offset, tile_count);
    let mut animation = None;
    let mut required_flags = None;
    let mut in_properties = false;
    let mut depth = 1_u32;

    loop {
        let offset = reader.buffer_position();
        match reader
            .read_event()
            .map_err(|error| TsxMetadataError::new(offset, format!("malformed XML: {error}")))?
        {
            Event::Start(element) if element.name().as_ref() == b"image" => {
                return Err(TsxMetadataError::new(
                    offset,
                    "`image` must be a direct child of `tileset`",
                ));
            }
            Event::Start(element) if element.name().as_ref() == b"animation" => {
                let tile_id = tile_id.clone()?;
                if depth != 1 {
                    return Err(TsxMetadataError::new(
                        offset,
                        "`animation` must be a direct child of `tile`",
                    ));
                }
                if animation.is_some() {
                    return Err(TsxMetadataError::new(
                        offset,
                        format!("tile {tile_id} has multiple `animation` elements"),
                    ));
                }
                let frames = parse_animation(reader, &element, offset, tile_count)?;
                animation = Some(TsxTileAnimation {
                    tile_id,
                    frames,
                    required_flags: Vec::new(),
                });
            }
            Event::Start(element) if element.name().as_ref() == b"frame" => {
                return Err(TsxMetadataError::new(
                    offset,
                    "`frame` must be a direct child of `animation`",
                ));
            }
            Event::Start(element) if element.name().as_ref() == b"property" => {
                return Err(custom_property_error(reader, &element, offset));
            }
            Event::Start(child) => {
                if depth == 1 {
                    in_properties = child.name().as_ref() == b"properties";
                }
                depth += 1;
            }
            Event::Empty(element) if element.name().as_ref() == b"image" => {
                return Err(TsxMetadataError::new(
                    offset,
                    "`image` must be a direct child of `tileset`",
                ));
            }
            Event::Empty(element) if element.name().as_ref() == b"animation" => {
                let tile_id = tile_id.clone()?;
                if depth != 1 {
                    return Err(TsxMetadataError::new(
                        offset,
                        "`animation` must be a direct child of `tile`",
                    ));
                }
                return Err(TsxMetadataError::new(
                    offset,
                    format!("tile {tile_id} animation must contain at least one `frame`"),
                ));
            }
            Event::Empty(element) if element.name().as_ref() == b"frame" => {
                return Err(TsxMetadataError::new(
                    offset,
                    "`frame` must be a direct child of `animation`",
                ));
            }
            Event::Empty(element) if element.name().as_ref() == b"property" => {
                let attrs = collect_attributes(reader, &element, offset)?;
                if !in_properties
                    || depth != 2
                    || attrs.get("name").map(String::as_str) != Some("animation_requires")
                {
                    return Err(custom_property_error(reader, &element, offset));
                }
                let flags: Vec<_> = required(&attrs, "value", offset)?
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                if flags.is_empty() || required_flags.replace(flags).is_some() {
                    return Err(TsxMetadataError::new(
                        offset,
                        "expected one nonempty animation_requires property",
                    ));
                }
            }
            Event::Empty(_) => {}
            Event::End(_) if depth == 1 => {
                if let Some(flags) = required_flags {
                    animation
                        .as_mut()
                        .ok_or_else(|| {
                            TsxMetadataError::new(offset, "animation_requires needs an animation")
                        })?
                        .required_flags = flags;
                }
                return Ok((tile_id?, animation));
            }
            Event::End(_) => depth -= 1,
            Event::Eof => {
                return Err(TsxMetadataError::new(
                    offset,
                    "unexpected end of XML before `tile` closed",
                ));
            }
            _ => {}
        }
    }
}

fn parse_tile_id(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
    tile_count: u32,
) -> Result<u32, TsxMetadataError> {
    let attributes = collect_attributes(reader, element, offset)?;
    reject_unknown_attributes(&attributes, &["id"], "tile", offset)?;
    let tile_id = u32_attribute(&attributes, "id", offset)?;
    if tile_id >= tile_count {
        return Err(TsxMetadataError::new(
            offset,
            format!("tile id {tile_id} is outside tilecount {tile_count}"),
        ));
    }
    Ok(tile_id)
}

fn parse_animation(
    reader: &mut Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
    tile_count: u32,
) -> Result<Vec<TsxAnimationFrame>, TsxMetadataError> {
    let attributes = collect_attributes(reader, element, offset)?;
    reject_unknown_attributes(&attributes, &[], "animation", offset)?;
    let mut frames = Vec::new();

    loop {
        let offset = reader.buffer_position();
        match reader
            .read_event()
            .map_err(|error| TsxMetadataError::new(offset, format!("malformed XML: {error}")))?
        {
            Event::Empty(element) if element.name().as_ref() == b"frame" => {
                frames.push(parse_animation_frame(reader, &element, offset, tile_count)?);
            }
            Event::Start(element) if element.name().as_ref() == b"frame" => {
                return Err(TsxMetadataError::new(
                    offset,
                    "animation `frame` must be an empty element",
                ));
            }
            Event::Start(element) | Event::Empty(element) => {
                let name = String::from_utf8_lossy(element.name().as_ref()).into_owned();
                return Err(TsxMetadataError::new(
                    offset,
                    format!("unsupported `{name}` child in `animation`"),
                ));
            }
            Event::Text(text) if text.as_ref().iter().all(u8::is_ascii_whitespace) => {}
            Event::Comment(_) => {}
            Event::End(_) => {
                if frames.is_empty() {
                    return Err(TsxMetadataError::new(
                        offset,
                        "animation must contain at least one `frame`",
                    ));
                }
                return Ok(frames);
            }
            Event::Eof => {
                return Err(TsxMetadataError::new(
                    offset,
                    "unexpected end of XML before `animation` closed",
                ));
            }
            _ => {
                return Err(TsxMetadataError::new(
                    offset,
                    "animation may contain only empty `frame` elements",
                ));
            }
        }
    }
}

fn parse_animation_frame(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
    tile_count: u32,
) -> Result<TsxAnimationFrame, TsxMetadataError> {
    let attributes = collect_attributes(reader, element, offset)?;
    reject_unknown_attributes(&attributes, &["tileid", "duration"], "frame", offset)?;
    let tile_id = u32_attribute(&attributes, "tileid", offset)?;
    if tile_id >= tile_count {
        return Err(TsxMetadataError::new(
            offset,
            format!("animation frame tileid {tile_id} is outside tilecount {tile_count}"),
        ));
    }
    Ok(TsxAnimationFrame {
        tile_id,
        duration_ms: positive_u32(&attributes, "duration", offset)?,
    })
}

fn reject_unknown_attributes(
    attributes: &std::collections::BTreeMap<String, String>,
    allowed: &[&str],
    element: &str,
    offset: u64,
) -> Result<(), TsxMetadataError> {
    if let Some(name) = attributes
        .keys()
        .find(|name| !allowed.contains(&name.as_str()))
    {
        return Err(TsxMetadataError::new(
            offset,
            format!("unsupported `{name}` attribute on `{element}`"),
        ));
    }
    Ok(())
}

fn animation_location_error(name: &[u8], offset: u64) -> TsxMetadataError {
    if name == b"animation" {
        TsxMetadataError::new(offset, "`animation` must be a direct child of `tile`")
    } else {
        TsxMetadataError::new(offset, "`frame` must be a direct child of `animation`")
    }
}

fn read_root(
    reader: &mut Reader<&[u8]>,
) -> Result<(quick_xml::events::BytesStart<'static>, u64, bool), TsxMetadataError> {
    loop {
        let offset = reader.buffer_position();
        match reader
            .read_event()
            .map_err(|error| TsxMetadataError::new(offset, format!("malformed XML: {error}")))?
        {
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_) => {}
            Event::Text(text) if text.as_ref().iter().all(u8::is_ascii_whitespace) => {}
            Event::Start(element) => return Ok((element.into_owned(), offset, false)),
            Event::Empty(element) => return Ok((element.into_owned(), offset, true)),
            Event::Eof => {
                return Err(TsxMetadataError::new(
                    offset,
                    "missing `tileset` root element",
                ));
            }
            _ => {
                return Err(TsxMetadataError::new(
                    offset,
                    "root element must be `tileset`",
                ));
            }
        }
    }
}

fn parse_tileset_attributes(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
) -> Result<(u32, u32, u32, u32), TsxMetadataError> {
    let attributes = collect_attributes(reader, element, offset)?;
    Ok((
        positive_u32(&attributes, "tilewidth", offset)?,
        positive_u32(&attributes, "tileheight", offset)?,
        positive_u32(&attributes, "columns", offset)?,
        positive_u32(&attributes, "tilecount", offset)?,
    ))
}

fn parse_image_attributes(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
    logical_tsx_path: &ScenarioRelativePath,
) -> Result<TsxImageMetadata, TsxMetadataError> {
    let attributes = collect_attributes(reader, element, offset)?;
    let source = required(&attributes, "source", offset)?;
    if source.trim().is_empty() {
        return Err(TsxMetadataError::new(
            offset,
            "invalid `source` attribute: image path must not be empty",
        ));
    }
    let source = logical_tsx_path
        .resolve_from_file(source)
        .map_err(|error| {
            TsxMetadataError::new(offset, format!("invalid `source` attribute: {error}"))
        })?;
    if !source.as_str().ends_with(".png") {
        return Err(TsxMetadataError::new(
            offset,
            format!("invalid `source` attribute `{source}`; expected a `.png` path"),
        ));
    }
    Ok(TsxImageMetadata {
        source,
        width: positive_u32(&attributes, "width", offset)?,
        height: positive_u32(&attributes, "height", offset)?,
    })
}

fn collect_attributes(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
) -> Result<std::collections::BTreeMap<String, String>, TsxMetadataError> {
    let mut attributes = std::collections::BTreeMap::new();
    let mut seen = HashSet::new();
    for attribute in element.attributes().with_checks(false) {
        let attribute = attribute.map_err(|error| {
            TsxMetadataError::new(offset, format!("invalid attribute: {error}"))
        })?;
        let name = str::from_utf8(attribute.key.as_ref())
            .map_err(|_| TsxMetadataError::new(offset, "attribute names must be UTF-8"))?;
        if !seen.insert(name.to_owned()) {
            return Err(TsxMetadataError::new(
                offset,
                format!("duplicate `{name}` attribute"),
            ));
        }
        let value = attribute
            .decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
            .map_err(|error| {
                TsxMetadataError::new(offset, format!("invalid `{name}` attribute: {error}"))
            })?
            .into_owned();
        attributes.insert(name.to_owned(), value);
    }
    Ok(attributes)
}

fn required<'a>(
    attributes: &'a std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<&'a str, TsxMetadataError> {
    attributes.get(name).map(String::as_str).ok_or_else(|| {
        TsxMetadataError::new(offset, format!("missing required `{name}` attribute"))
    })
}

fn positive_u32(
    attributes: &std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<u32, TsxMetadataError> {
    let parsed = u32_attribute(attributes, name, offset)?;
    if parsed == 0 {
        return Err(TsxMetadataError::new(
            offset,
            format!("invalid `{name}` attribute `0`; expected positive u32"),
        ));
    }
    Ok(parsed)
}

fn u32_attribute(
    attributes: &std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<u32, TsxMetadataError> {
    let value = required(attributes, name, offset)?;
    value.parse::<u32>().map_err(|_| {
        TsxMetadataError::new(
            offset,
            format!("invalid `{name}` attribute `{value}`; expected u32"),
        )
    })
}

fn validate_atlas_geometry(
    tile_width: u32,
    tile_height: u32,
    columns: u32,
    tile_count: u32,
    image: &TsxImageMetadata,
    offset: u64,
) -> Result<(), TsxMetadataError> {
    let rows = tile_count.div_ceil(columns);
    let minimum_width = tile_width.checked_mul(columns).ok_or_else(|| {
        TsxMetadataError::new(offset, "tile width and columns overflow atlas geometry")
    })?;
    let minimum_height = tile_height.checked_mul(rows).ok_or_else(|| {
        TsxMetadataError::new(offset, "tile height and rows overflow atlas geometry")
    })?;
    if image.width < minimum_width || image.height < minimum_height {
        return Err(TsxMetadataError::new(
            offset,
            "image dimensions cannot contain the declared tile grid",
        ));
    }
    Ok(())
}

fn require_document_end(reader: &mut Reader<&[u8]>) -> Result<(), TsxMetadataError> {
    loop {
        let offset = reader.buffer_position();
        match reader
            .read_event()
            .map_err(|error| TsxMetadataError::new(offset, format!("malformed XML: {error}")))?
        {
            Event::Comment(_) | Event::PI(_) => {}
            Event::Text(text) if text.as_ref().iter().all(u8::is_ascii_whitespace) => {}
            Event::Eof => return Ok(()),
            _ => {
                return Err(TsxMetadataError::new(
                    offset,
                    "unexpected content after `tileset` root element",
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use super::*;

    use crate::test_support::scenario_package_dir;
    use crate::tmx_header::scan_tmx_external_tilesets_for_test;

    const VALID: &str = include_str!("../../../tests/fixtures/tsx-metadata/invented-atlas.tsx");
    const VALID_ANIMATION: &str =
        include_str!("../../../tests/fixtures/tsx-metadata/invented-animation.tsx");

    fn owner() -> ScenarioRelativePath {
        ScenarioRelativePath::try_from("media/tilesets/fixtures/invented.tsx").unwrap()
    }

    #[test]
    fn parses_one_root_image_and_normalizes_its_containing_file_relative_path() {
        let metadata = parse_tsx_tileset_metadata(VALID, &owner()).unwrap();
        assert_eq!(metadata.tile_width(), 32);
        assert_eq!(metadata.tile_height(), 16);
        assert_eq!(metadata.columns(), 3);
        assert_eq!(metadata.tile_count(), 5);
        assert_eq!(
            metadata.image().source().as_str(),
            "media/images/invented.png"
        );
        assert_eq!(
            (metadata.image().width(), metadata.image().height()),
            (100, 32)
        );
        assert!(metadata.animations().is_empty());
    }

    #[test]
    fn rejects_every_custom_property_on_tiles_and_tilesets() {
        for property in [
            r#"<property name="sort_base_y" type="int" value="64"/>"#,
            r#"<property name="desc" value="crate"/>"#,
            r#"<property name="note">text</property>"#,
        ] {
            let on_tile = VALID.replace(
                "</tileset>",
                &format!("<tile id=\"1\"><properties>{property}</properties></tile></tileset>"),
            );
            let on_tileset = VALID.replace(
                "</tileset>",
                &format!("<properties>{property}</properties></tileset>"),
            );
            for xml in [on_tile, on_tileset] {
                let error = parse_tsx_tileset_metadata(&xml, &owner()).unwrap_err();
                assert!(
                    error.to_string().contains("custom properties"),
                    "{property}: {error}"
                );
            }
        }
    }

    #[test]
    fn conditional_map_tiles_hold_the_base_or_loop_at_frame_boundaries() {
        let xml = VALID_ANIMATION.replacen("<animation>",r#"<properties><property name="animation_requires" value="east west"/></properties><animation>"#,1);
        let metadata = parse_tsx_tileset_metadata(&xml, &owner()).unwrap();
        let tile = &metadata.animations()[0];
        assert_eq!(tile.map_tile_at(75, |flag| flag == "east"), 0);
        assert_eq!(
            [0, 74, 75, 199, 200, 399, 400].map(|ms| tile.map_tile_at(ms, |_| true)),
            [1, 1, 2, 2, 3, 3, 1]
        );
        assert_eq!(metadata.animations()[1].map_tile_at(0, |_| false), 5);
    }

    #[test]
    fn retains_animation_owner_frame_order_tile_ids_and_durations() {
        let metadata = parse_tsx_tileset_metadata(VALID_ANIMATION, &owner()).unwrap();
        let animations = metadata.animations();
        assert_eq!(
            animations
                .iter()
                .map(TsxTileAnimation::tile_id)
                .collect::<Vec<_>>(),
            [0, 4]
        );
        assert_eq!(
            animations[0]
                .frames()
                .iter()
                .copied()
                .map(|frame| (frame.tile_id(), frame.duration_ms()))
                .collect::<Vec<_>>(),
            [(1, 75), (2, 125), (3, 200)]
        );
        assert_eq!(
            animations[1]
                .frames()
                .iter()
                .copied()
                .map(|frame| (frame.tile_id(), frame.duration_ms()))
                .collect::<Vec<_>>(),
            [(5, 40), (4, 60)]
        );
    }

    #[test]
    fn rejects_required_attribute_and_geometry_failures() {
        for (xml, expected) in [
            (
                r#"<tileset tileheight="1" columns="1" tilecount="1"><image source="a.png" width="1" height="1"/></tileset>"#,
                "missing required `tilewidth` attribute",
            ),
            (
                r#"<tileset tilewidth="1" tileheight="1" columns="2" tilecount="1"><image source="a.png" width="2" height="1"/></tileset>"#,
                "`columns` must not exceed `tilecount`",
            ),
            (
                r#"<tileset tilewidth="16" tileheight="16" columns="2" tilecount="3"><image source="a.png" width="31" height="32"/></tileset>"#,
                "image dimensions cannot contain the declared tile grid",
            ),
        ] {
            assert_eq!(
                parse_tsx_tileset_metadata(xml, &owner())
                    .unwrap_err()
                    .detail,
                expected
            );
        }
    }

    #[test]
    fn rejects_duplicate_nested_multiple_nonempty_and_trailing_images() {
        for (xml, expected) in [
            (
                r#"<tileset tilewidth="1" tilewidth="2" tileheight="1" columns="1" tilecount="1"><image source="a.png" width="1" height="1"/></tileset>"#,
                "duplicate `tilewidth` attribute",
            ),
            (
                r#"<tileset tilewidth="1" tileheight="1" columns="1" tilecount="1"><tile><image source="a.png" width="1" height="1"/></tile></tileset>"#,
                "`image` must be a direct child of `tileset`",
            ),
            (
                r#"<tileset tilewidth="1" tileheight="1" columns="1" tilecount="1"><image source="a.png" width="1" height="1"></image></tileset>"#,
                "root-level `image` must be an empty element",
            ),
            (
                r#"<tileset tilewidth="1" tileheight="1" columns="1" tilecount="1"><image source="a.png" width="1" height="1"/><image source="b.png" width="1" height="1"/></tileset>"#,
                "multiple root-level `image` elements are unsupported",
            ),
            (
                r#"<tileset tilewidth="1" tileheight="1" columns="1" tilecount="1"><image source="a.png" width="1" height="1"/></tileset><trailing/>"#,
                "unexpected content after `tileset` root element",
            ),
        ] {
            let error = parse_tsx_tileset_metadata(xml, &owner()).unwrap_err();
            assert_eq!(error.detail, expected);
            assert!(error.offset() <= xml.len() as u64);
        }
    }

    #[test]
    fn rejects_unsafe_or_non_external_image_sources() {
        for source in [
            "",
            "   ",
            "/image.png",
            "C:/image.png",
            "https://example.invalid/image.png",
            "..\\image.png",
            "../../../../outside.png",
            "data:image/png;base64,invented",
            "image.webp",
        ] {
            let xml = format!(
                r#"<tileset tilewidth="1" tileheight="1" columns="1" tilecount="1"><image source="{source}" width="1" height="1"/></tileset>"#
            );
            assert!(
                parse_tsx_tileset_metadata(&xml, &owner()).is_err(),
                "{source:?} must be rejected"
            );
        }
    }

    #[test]
    fn rejects_invalid_animation_structure_attributes_ranges_and_durations() {
        let cases = [
            (
                r#"<tile id="0"><animation/></tile>"#,
                "tile 0 animation must contain at least one `frame`",
            ),
            (
                r#"<tile id="0"><animation></animation></tile>"#,
                "animation must contain at least one `frame`",
            ),
            (
                r#"<tile id="0"><animation><frame tileid="1" duration="1"></frame></animation></tile>"#,
                "animation `frame` must be an empty element",
            ),
            (
                r#"<tile id="0"><animation><frame tileid="1"/></animation></tile>"#,
                "missing required `duration` attribute",
            ),
            (
                r#"<tile id="0"><animation><frame duration="1"/></animation></tile>"#,
                "missing required `tileid` attribute",
            ),
            (
                r#"<tile id="0"><animation><frame tileid="1" duration="0"/></animation></tile>"#,
                "invalid `duration` attribute `0`; expected positive u32",
            ),
            (
                r#"<tile id="0"><animation><frame tileid="1" duration="-1"/></animation></tile>"#,
                "invalid `duration` attribute `-1`; expected u32",
            ),
            (
                r#"<tile id="0"><animation><frame tileid="6" duration="1"/></animation></tile>"#,
                "animation frame tileid 6 is outside tilecount 6",
            ),
            (
                r#"<tile id="6"><animation><frame tileid="1" duration="1"/></animation></tile>"#,
                "tile id 6 is outside tilecount 6",
            ),
            (
                r#"<tile id="0"><animation loop="true"><frame tileid="1" duration="1"/></animation></tile>"#,
                "unsupported `loop` attribute on `animation`",
            ),
            (
                r#"<tile id="0"><animation><frame tileid="1" duration="1" extra="no"/></animation></tile>"#,
                "unsupported `extra` attribute on `frame`",
            ),
            (
                r#"<tile id="0"><animation><properties/></animation></tile>"#,
                "unsupported `properties` child in `animation`",
            ),
            (
                r#"<tile id="0"><animation><frame tileid="1" duration="1"/></animation><animation><frame tileid="2" duration="1"/></animation></tile>"#,
                "tile 0 has multiple `animation` elements",
            ),
        ];

        for (tile, expected) in cases {
            let xml = format!(
                r#"<tileset tilewidth="16" tileheight="16" columns="3" tilecount="6"><image source="a.png" width="48" height="32"/>{tile}</tileset>"#
            );
            assert_eq!(
                parse_tsx_tileset_metadata(&xml, &owner())
                    .unwrap_err()
                    .detail,
                expected,
                "fixture: {tile}"
            );
        }
    }

    #[test]
    fn rejects_duplicate_animation_owner_tiles_and_misplaced_animation_elements() {
        for (tiles, expected) in [
            (
                r#"<tile id="0"/><tile id="0"><animation><frame tileid="1" duration="1"/></animation></tile>"#,
                "duplicate tile definition for id 0",
            ),
            (
                r#"<animation><frame tileid="1" duration="1"/></animation>"#,
                "`animation` must be a direct child of `tile`",
            ),
            (
                r#"<frame tileid="1" duration="1"/>"#,
                "`frame` must be a direct child of `animation`",
            ),
            (
                r#"<tile id="0"><properties><animation><frame tileid="1" duration="1"/></animation></properties></tile>"#,
                "`animation` must be a direct child of `tile`",
            ),
        ] {
            let xml = format!(
                r#"<tileset tilewidth="16" tileheight="16" columns="3" tilecount="6"><image source="a.png" width="48" height="32"/>{tiles}</tileset>"#
            );
            assert_eq!(
                parse_tsx_tileset_metadata(&xml, &owner())
                    .unwrap_err()
                    .detail,
                expected
            );
        }
    }

    #[test]
    fn audits_aric_animation_frames_from_the_shipped_scenario() {
        let scenario_root = scenario_package_dir();
        let logical =
            ScenarioRelativePath::try_from("media/sprites/party/01_aric_walk.tsx").unwrap();
        let xml = fs::read_to_string(Path::new(&scenario_root).join(logical.as_str()))
            .expect("Aric TSX should be readable");
        let metadata = parse_tsx_tileset_metadata(&xml, &logical).unwrap();

        assert_eq!(metadata.tile_count(), 36);
        assert_eq!(metadata.animations().len(), 4);
        for (animation, expected_owner) in metadata.animations().iter().zip([0_u32, 9, 18, 27]) {
            assert_eq!(animation.tile_id(), expected_owner);
            assert_eq!(animation.frames().len(), 8);
            assert_eq!(
                animation
                    .frames()
                    .iter()
                    .copied()
                    .map(TsxAnimationFrame::tile_id)
                    .collect::<Vec<_>>(),
                (expected_owner + 1..=expected_owner + 8).collect::<Vec<_>>()
            );
            assert!(
                animation
                    .frames()
                    .iter()
                    .copied()
                    .all(|frame| frame.duration_ms() == 100)
            );
        }
    }

    #[test]
    fn audits_external_tsx_targets_discovered_from_shipped_tmx_references() {
        let maps = scenario_package_dir().join("media/maps");
        let maps = Path::new(&maps);
        let scenario_root = maps
            .parent()
            .and_then(Path::parent)
            .expect("TMX directory should be nested below the scenario root");
        let mut maps = crate::scenario_map_path::map_tmx_files(maps)
            .expect("TMX map directory should be readable");
        maps.sort();

        let mut targets = BTreeSet::new();
        for map in &maps {
            let logical = map
                .strip_prefix(scenario_root)
                .expect("TMX should be inside scenario root")
                .to_str()
                .expect("pinned scenario paths should be UTF-8");
            let logical = ScenarioRelativePath::try_from(logical).unwrap();
            let xml = fs::read_to_string(map).expect("TMX should be readable");
            let document = scan_tmx_external_tilesets_for_test(&xml, &logical)
                .unwrap_or_else(|error| panic!("{logical}: {error}"));
            targets.extend(
                document
                    .external_tilesets()
                    .iter()
                    .map(|reference| reference.source().clone()),
            );
        }

        for target in &targets {
            let path = scenario_root.join(target.as_str());
            assert!(path.is_file(), "missing discovered TSX target {target}");
            let xml = fs::read_to_string(&path).expect("TSX target should be readable");
            let metadata = parse_tsx_tileset_metadata(&xml, target)
                .unwrap_or_else(|error| panic!("{target}: {error}"));
            assert!(
                scenario_root
                    .join(metadata.image().source().as_str())
                    .is_file()
            );
        }
        assert_eq!(maps.len(), 93);
        // Distinct tilesets include Jep's Shaft and the reusable wall shadows.
        // The interiors share one project-authored `interior/interior.tsx`, because the
        // third-party tileset pack it replaced forbids redistribution.
        // terrain-v8 (terrain-v7 plus project-made tiles) joined on 2026-12-06, and
        // Final Stronghold's terrain-backing left the same day, and terrain-v7 was retired
        // once terrain-v8 replaced it everywhere. The shared stairs tileset joined on 2026-12-07.
        assert_eq!(targets.len(), 57);
    }
}
