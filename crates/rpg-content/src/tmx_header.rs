//! Strict, renderer-independent metadata from a finite orthogonal TMX document.
//!
//! The header-only API intentionally stops after the `<map>` start tag. The owned document API
//! additionally scans direct external tileset references, finite CSV tile layers, and direct
//! rectangle object groups, decoding orthogonal tile transforms from each raw GID.

use std::{
    collections::{BTreeMap, HashSet},
    fmt, str,
};

use quick_xml::{Reader, XmlVersion, events::Event};

use crate::scenario_path::ScenarioRelativePath;
use crate::tsx_metadata::TsxTilesetMetadata;

mod layer_role;
mod object_group;
mod scan;
mod tile_layer;

pub use layer_role::TmxLayerRole;
use object_group::{parse_empty_object_group, parse_object_group};
#[cfg(test)]
pub use scan::scan_tmx_external_tilesets_for_test;
use scan::scan_tmx_map_document;
use tile_layer::parse_tile_layer;

/// The only map orientation supported by the current fixed-grid runtime profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TmxOrientation {
    Orthogonal,
}

/// Validated dimensions and orientation of a finite TMX map.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TmxMapHeader {
    orientation: TmxOrientation,
    width: u32,
    height: u32,
    tile_width: u32,
    tile_height: u32,
}

impl TmxMapHeader {
    pub const fn orientation(self) -> TmxOrientation {
        self.orientation
    }

    pub const fn width(self) -> u32 {
        self.width
    }

    pub const fn height(self) -> u32 {
        self.height
    }

    pub const fn tile_width(self) -> u32 {
        self.tile_width
    }

    pub const fn tile_height(self) -> u32 {
        self.tile_height
    }
}

/// A location-safe TMX root-header failure. Byte offsets are relative to the supplied XML.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TmxHeaderError {
    offset: u64,
    detail: String,
}

impl TmxHeaderError {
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

impl fmt::Display for TmxHeaderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "TMX map header at byte {}: {}",
            self.offset, self.detail
        )
    }
}

impl std::error::Error for TmxHeaderError {}

/// One ordered external TSX dependency declared directly below the TMX map root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TmxExternalTileset {
    first_gid: u32,
    source: ScenarioRelativePath,
}

const TILED_HORIZONTAL_FLIP_FLAG: u32 = 0x8000_0000;
const TILED_VERTICAL_FLIP_FLAG: u32 = 0x4000_0000;
const TILED_DIAGONAL_FLIP_FLAG: u32 = 0x2000_0000;
const TILED_120_DEGREE_ROTATION_FLAG: u32 = 0x1000_0000;
const TILED_TRANSFORM_FLAGS: u32 = TILED_HORIZONTAL_FLIP_FLAG
    | TILED_VERTICAL_FLIP_FLAG
    | TILED_DIAGONAL_FLIP_FLAG
    | TILED_120_DEGREE_ROTATION_FLAG;

/// One decoded orthogonal Tiled global ID and its independent transform flags.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TmxTileGid {
    global_id: u32,
    flip_horizontally: bool,
    flip_vertically: bool,
    flip_diagonally: bool,
}

impl TmxTileGid {
    fn decode_orthogonal(raw_gid: u32) -> Result<Self, TmxTileGidError> {
        if raw_gid & TILED_120_DEGREE_ROTATION_FLAG != 0 {
            return Err(TmxTileGidError::Unsupported120DegreeRotation);
        }
        Ok(Self {
            global_id: raw_gid & !TILED_TRANSFORM_FLAGS,
            flip_horizontally: raw_gid & TILED_HORIZONTAL_FLIP_FLAG != 0,
            flip_vertically: raw_gid & TILED_VERTICAL_FLIP_FLAG != 0,
            flip_diagonally: raw_gid & TILED_DIAGONAL_FLIP_FLAG != 0,
        })
    }

    pub const fn global_id(self) -> u32 {
        self.global_id
    }

    pub const fn is_empty(self) -> bool {
        self.global_id == 0
    }

    pub const fn flip_horizontally(self) -> bool {
        self.flip_horizontally
    }

    pub const fn flip_vertically(self) -> bool {
        self.flip_vertically
    }

    pub const fn flip_diagonally(self) -> bool {
        self.flip_diagonally
    }

    #[cfg(test)]
    const fn raw_gid(self) -> u32 {
        self.global_id
            | if self.flip_horizontally {
                TILED_HORIZONTAL_FLIP_FLAG
            } else {
                0
            }
            | if self.flip_vertically {
                TILED_VERTICAL_FLIP_FLAG
            } else {
                0
            }
            | if self.flip_diagonally {
                TILED_DIAGONAL_FLIP_FLAG
            } else {
                0
            }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TmxTileGidError {
    Unsupported120DegreeRotation,
}

/// One finite tile layer with decoded Tiled global IDs in row-major order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TmxTileLayer {
    id: u32,
    name: String,
    width: u32,
    height: u32,
    visible: bool,
    sort_base_y_overrides: BTreeMap<(u32, u32), u32>,
    gids: Vec<TmxTileGid>,
    group_path: Vec<String>,
}

/// One ordered direct TMX object group from the supported game-data allowlist.
#[derive(Clone, Debug, PartialEq)]
pub struct TmxObjectGroup {
    id: u32,
    name: String,
    objects: Vec<TmxRectangleObject>,
    tile_layer_index: usize,
    group_path: Vec<String>,
}

impl TmxObjectGroup {
    pub const fn tile_layer_index(&self) -> usize {
        self.tile_layer_index
    }

    pub const fn id(&self) -> u32 {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn objects(&self) -> &[TmxRectangleObject] {
        &self.objects
    }
}

/// Map-space bounds and typed properties for a rectangle or an item-box tile object.
/// Object coordinates include the enclosing object group's pixel offset.
#[derive(Clone, Debug, PartialEq)]
pub struct TmxRectangleObject {
    id: u32,
    name: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    properties: Vec<TmxProperty>,
    gid: Option<TmxTileGid>,
}

impl TmxRectangleObject {
    pub const fn gid(&self) -> Option<TmxTileGid> {
        self.gid
    }

    pub const fn id(&self) -> u32 {
        self.id
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub const fn x(&self) -> f64 {
        self.x
    }

    pub const fn y(&self) -> f64 {
        self.y
    }

    pub const fn width(&self) -> f64 {
        self.width
    }

    pub const fn height(&self) -> f64 {
        self.height
    }

    pub fn properties(&self) -> &[TmxProperty] {
        &self.properties
    }
}

/// One named Tiled property in authored source order.
#[derive(Clone, Debug, PartialEq)]
pub struct TmxProperty {
    name: String,
    value: TmxPropertyValue,
}

impl TmxProperty {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn value(&self) -> &TmxPropertyValue {
        &self.value
    }
}

/// The strict scalar property types accepted by the TMX profile.
#[derive(Clone, Debug, PartialEq)]
pub enum TmxPropertyValue {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
}

impl TmxTileLayer {
    pub const fn id(&self) -> u32 {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    pub const fn visible(&self) -> bool {
        self.visible
    }

    /// Per-cell baseline override for variable-height objects in the `Occlusion/y-sorted` layer.
    pub fn sort_base_y_at(&self, column: u32, row: u32) -> Option<u32> {
        self.sort_base_y_overrides.get(&(column, row)).copied()
    }

    pub fn gids(&self) -> &[TmxTileGid] {
        &self.gids
    }

    pub fn gid_at(&self, column: u32, row: u32) -> Option<TmxTileGid> {
        if column >= self.width || row >= self.height {
            return None;
        }
        let index = usize::try_from(row.checked_mul(self.width)?.checked_add(column)?).ok()?;
        self.gids.get(index).copied()
    }
}

impl TmxExternalTileset {
    pub const fn first_gid(&self) -> u32 {
        self.first_gid
    }

    pub fn source(&self) -> &ScenarioRelativePath {
        &self.source
    }
}

/// Validated ordered external-tileset ranges for resolving decoded TMX tile GIDs.
#[derive(Clone, Debug)]
pub struct TmxTilesetRanges<'a> {
    ranges: Vec<TmxTilesetRange<'a>>,
}

#[derive(Clone, Copy, Debug)]
struct TmxTilesetRange<'a> {
    tileset: &'a TmxExternalTileset,
    exclusive_end: u32,
}

impl<'a> TmxTilesetRanges<'a> {
    /// Couples each ordered TMX reference to its parsed external TSX metadata.
    pub fn try_new(
        tilesets: impl IntoIterator<Item = (&'a TmxExternalTileset, &'a TsxTilesetMetadata)>,
    ) -> Result<Self, TmxGidResolutionError> {
        let mut ranges: Vec<TmxTilesetRange<'a>> = Vec::new();
        for (tileset, metadata) in tilesets {
            let exclusive_end = tileset.first_gid.checked_add(metadata.tile_count()).ok_or(
                TmxGidResolutionError::TilesetRangeOverflow {
                    first_gid: tileset.first_gid,
                    tile_count: metadata.tile_count(),
                },
            )?;
            if let Some(previous) = ranges.last() {
                if tileset.first_gid <= previous.tileset.first_gid {
                    return Err(TmxGidResolutionError::TilesetsNotStrictlyOrdered {
                        previous_first_gid: previous.tileset.first_gid,
                        first_gid: tileset.first_gid,
                    });
                }
                if tileset.first_gid < previous.exclusive_end {
                    return Err(TmxGidResolutionError::OverlappingTilesets {
                        previous_first_gid: previous.tileset.first_gid,
                        previous_exclusive_end: previous.exclusive_end,
                        first_gid: tileset.first_gid,
                    });
                }
            }
            ranges.push(TmxTilesetRange {
                tileset,
                exclusive_end,
            });
        }
        Ok(Self { ranges })
    }

    /// Resolves a decoded, non-empty global ID while retaining its transform flags.
    pub fn resolve(
        &self,
        gid: TmxTileGid,
    ) -> Result<Option<TmxResolvedTile<'a>>, TmxGidResolutionError> {
        if gid.is_empty() {
            return Ok(None);
        }
        let range_index = self
            .ranges
            .partition_point(|range| range.tileset.first_gid <= gid.global_id());
        let Some(range) = range_index
            .checked_sub(1)
            .and_then(|index| self.ranges.get(index))
        else {
            return Err(TmxGidResolutionError::UnmappedGlobalId(gid.global_id()));
        };
        if gid.global_id() >= range.exclusive_end {
            return Err(TmxGidResolutionError::UnmappedGlobalId(gid.global_id()));
        }
        Ok(Some(TmxResolvedTile {
            gid,
            tileset: range.tileset,
            local_id: gid.global_id() - range.tileset.first_gid,
        }))
    }
}

/// One decoded map tile resolved to its external tileset and zero-based local ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TmxResolvedTile<'a> {
    gid: TmxTileGid,
    tileset: &'a TmxExternalTileset,
    local_id: u32,
}

impl<'a> TmxResolvedTile<'a> {
    pub const fn gid(self) -> TmxTileGid {
        self.gid
    }

    pub const fn tileset(self) -> &'a TmxExternalTileset {
        self.tileset
    }

    pub const fn local_id(self) -> u32 {
        self.local_id
    }
}

/// Failure to construct or query strict ordered external-tileset ranges.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TmxGidResolutionError {
    TilesetRangeOverflow {
        first_gid: u32,
        tile_count: u32,
    },
    TilesetsNotStrictlyOrdered {
        previous_first_gid: u32,
        first_gid: u32,
    },
    OverlappingTilesets {
        previous_first_gid: u32,
        previous_exclusive_end: u32,
        first_gid: u32,
    },
    UnmappedGlobalId(u32),
}

impl fmt::Display for TmxGidResolutionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TilesetRangeOverflow {
                first_gid,
                tile_count,
            } => write!(
                formatter,
                "tileset range firstgid {first_gid} plus tilecount {tile_count} exceeds u32"
            ),
            Self::TilesetsNotStrictlyOrdered {
                previous_first_gid,
                first_gid,
            } => write!(
                formatter,
                "tileset firstgid {first_gid} must be greater than preceding firstgid {previous_first_gid}"
            ),
            Self::OverlappingTilesets {
                previous_first_gid,
                previous_exclusive_end,
                first_gid,
            } => write!(
                formatter,
                "tileset firstgid {first_gid} overlaps range {previous_first_gid}..{previous_exclusive_end}"
            ),
            Self::UnmappedGlobalId(global_id) => {
                write!(
                    formatter,
                    "global tile ID {global_id} is outside every tileset range"
                )
            }
        }
    }
}

impl std::error::Error for TmxGidResolutionError {}

/// The single owned TMX parse result extended by later M4 milestones.
#[derive(Clone, Debug, PartialEq)]
pub struct TmxMapDocument {
    header: TmxMapHeader,
    external_tilesets: Vec<TmxExternalTileset>,
    tile_layers: Vec<TmxTileLayer>,
    object_groups: Vec<TmxObjectGroup>,
}

impl TmxMapDocument {
    pub const fn header(&self) -> TmxMapHeader {
        self.header
    }

    pub fn external_tilesets(&self) -> &[TmxExternalTileset] {
        &self.external_tilesets
    }

    pub fn tile_layers(&self) -> &[TmxTileLayer] {
        &self.tile_layers
    }

    pub fn object_groups(&self) -> &[TmxObjectGroup] {
        &self.object_groups
    }
}

/// A location-safe failure while parsing an owned TMX document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TmxMapDocumentError {
    offset: u64,
    detail: String,
}

impl TmxMapDocumentError {
    fn new(offset: u64, detail: impl Into<String>) -> Self {
        Self {
            offset,
            detail: detail.into(),
        }
    }

    fn from_header(error: TmxHeaderError) -> Self {
        Self::new(error.offset, error.detail)
    }

    fn is_inline_tileset(&self) -> bool {
        self.detail == "inline `tileset` without `source` is unsupported"
    }

    #[cfg(test)]
    fn offset(&self) -> u64 {
        self.offset
    }
}

impl fmt::Display for TmxMapDocumentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "TMX map document at byte {}: {}",
            self.offset, self.detail
        )
    }
}

impl std::error::Error for TmxMapDocumentError {}

struct TmxMapScan {
    document: TmxMapDocument,
    first_inline_error: Option<TmxMapDocumentError>,
    inline_tilesets: usize,
}

/// Parses only the root `<map>` header.
///
/// Tiled defines an omitted `infinite` attribute as finite (`0`); this parser pins that default.
/// Explicit `infinite="1"` is rejected because chunked infinite maps are outside M4's profile.
pub fn parse_tmx_map_header(xml: &str) -> Result<TmxMapHeader, TmxHeaderError> {
    let mut reader = Reader::from_str(xml);
    loop {
        let offset = reader.buffer_position();
        match reader
            .read_event()
            .map_err(|error| TmxHeaderError::new(offset, format!("malformed XML: {error}")))?
        {
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_) => {}
            Event::Text(text) if text.as_ref().iter().all(u8::is_ascii_whitespace) => {}
            Event::Start(element) | Event::Empty(element) => {
                if element.name().as_ref() != b"map" {
                    return Err(TmxHeaderError::new(offset, "root element must be `map`"));
                }
                return parse_map_attributes(&reader, &element, offset);
            }
            Event::Eof => return Err(TmxHeaderError::new(offset, "missing `map` root element")),
            _ => return Err(TmxHeaderError::new(offset, "root element must be `map`")),
        }
    }
}

/// Parses the TMX root once into the shared document owned by later M4 stages.
///
/// External TSX paths are resolved lexically relative to `logical_tmx_path`. Other root children
/// remain uninterpreted until their owning milestone, matching the M4.01 header-only tolerance.
pub fn parse_tmx_map_document(
    xml: &str,
    logical_tmx_path: &ScenarioRelativePath,
) -> Result<TmxMapDocument, TmxMapDocumentError> {
    if !logical_tmx_path.as_str().ends_with(".tmx") {
        return Err(TmxMapDocumentError::new(
            0,
            "logical owner path must identify a `.tmx` file",
        ));
    }
    let scan = scan_tmx_map_document(xml, logical_tmx_path)?;
    if let Some(error) = scan.first_inline_error {
        Err(error)
    } else {
        Ok(scan.document)
    }
}

fn parse_typed_properties(
    reader: &mut Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
) -> Result<Vec<TmxProperty>, TmxMapDocumentError> {
    require_no_attributes(reader, element, offset, "properties")?;
    let mut properties = Vec::new();
    let mut names = HashSet::new();
    loop {
        let child_offset = reader.buffer_position();
        match reader.read_event().map_err(|error| {
            TmxMapDocumentError::new(child_offset, format!("malformed XML: {error}"))
        })? {
            Event::Empty(child) if child.name().as_ref() == b"property" => {
                let property = parse_typed_property(reader, &child, child_offset, None)?;
                if !names.insert(property.name.clone()) {
                    return Err(TmxMapDocumentError::new(
                        child_offset,
                        format!("duplicate property name `{}`", property.name),
                    ));
                }
                properties.push(property);
            }
            Event::Start(child) if child.name().as_ref() == b"property" => {
                let text = read_property_text(reader, child_offset)?;
                let property = parse_typed_property(reader, &child, child_offset, Some(text))?;
                if !names.insert(property.name.clone()) {
                    return Err(TmxMapDocumentError::new(
                        child_offset,
                        format!("duplicate property name `{}`", property.name),
                    ));
                }
                properties.push(property);
            }
            Event::Start(child) | Event::Empty(child) => {
                let child_name = str::from_utf8(child.name().as_ref())
                    .unwrap_or("non-UTF-8")
                    .to_owned();
                return Err(TmxMapDocumentError::new(
                    child_offset,
                    format!("unsupported `{child_name}` child in `properties`"),
                ));
            }
            Event::Text(text) if text.as_ref().iter().all(u8::is_ascii_whitespace) => {}
            Event::Comment(_) => {}
            Event::End(end) if end.name().as_ref() == b"properties" => return Ok(properties),
            Event::End(_) => {
                return Err(TmxMapDocumentError::new(
                    child_offset,
                    "unexpected closing element in `properties`",
                ));
            }
            Event::Eof => {
                return Err(TmxMapDocumentError::new(
                    child_offset,
                    "unexpected end of XML before `properties` closed",
                ));
            }
            _ => {
                return Err(TmxMapDocumentError::new(
                    child_offset,
                    "`properties` may contain `property` elements only",
                ));
            }
        }
    }
}

fn parse_typed_property(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
    text: Option<String>,
) -> Result<TmxProperty, TmxMapDocumentError> {
    let attributes = collect_document_attributes(reader, element, offset)?;
    if let Some(attribute) = attributes
        .keys()
        .find(|attribute| !matches!(attribute.as_str(), "name" | "type" | "value"))
    {
        return Err(TmxMapDocumentError::new(
            offset,
            format!("unsupported `property` attribute `{attribute}`"),
        ));
    }
    let name = required_document_attribute(&attributes, "name", offset)?;
    if name.trim().is_empty() {
        return Err(TmxMapDocumentError::new(
            offset,
            "invalid `name` attribute: property name must not be empty",
        ));
    }
    let property_type = attributes
        .get("type")
        .map(String::as_str)
        .unwrap_or("string");
    if !matches!(property_type, "string" | "int" | "float" | "bool") {
        return Err(TmxMapDocumentError::new(
            offset,
            format!("unsupported property type `{property_type}` for `{name}`"),
        ));
    }
    if attributes.contains_key("value") && text.as_ref().is_some_and(|text| !text.is_empty()) {
        return Err(TmxMapDocumentError::new(
            offset,
            format!("property `{name}` must use either the `value` attribute or text, not both"),
        ));
    }
    let source_value = attributes
        .get("value")
        .cloned()
        .or(text)
        .unwrap_or_default();
    if source_value.is_empty() && property_type != "string" {
        return Err(TmxMapDocumentError::new(
            offset,
            format!("property `{name}` of type `{property_type}` requires a value"),
        ));
    }
    let value = match property_type {
        "string" => TmxPropertyValue::String(source_value),
        "int" => TmxPropertyValue::Integer(source_value.parse::<i64>().map_err(|_| {
            TmxMapDocumentError::new(
                offset,
                format!("property `{name}` has invalid integer value `{source_value}`"),
            )
        })?),
        "float" => {
            let parsed = source_value.parse::<f64>().map_err(|_| {
                TmxMapDocumentError::new(
                    offset,
                    format!("property `{name}` has invalid finite float value `{source_value}`"),
                )
            })?;
            if !parsed.is_finite() {
                return Err(TmxMapDocumentError::new(
                    offset,
                    format!("property `{name}` has invalid finite float value `{source_value}`"),
                ));
            }
            TmxPropertyValue::Float(parsed)
        }
        "bool" => match source_value.as_str() {
            "true" => TmxPropertyValue::Boolean(true),
            "false" => TmxPropertyValue::Boolean(false),
            _ => {
                return Err(TmxMapDocumentError::new(
                    offset,
                    format!("property `{name}` has invalid boolean value `{source_value}`"),
                ));
            }
        },
        _ => unreachable!("property type allowlist checked above"),
    };
    Ok(TmxProperty {
        name: name.to_owned(),
        value,
    })
}

fn read_property_text(
    reader: &mut Reader<&[u8]>,
    property_offset: u64,
) -> Result<String, TmxMapDocumentError> {
    let mut text_value = String::new();
    loop {
        let offset = reader.buffer_position();
        match reader
            .read_event()
            .map_err(|error| TmxMapDocumentError::new(offset, format!("malformed XML: {error}")))?
        {
            Event::Text(text) => text_value.push_str(
                &text.xml_content(XmlVersion::Implicit1_0).map_err(|error| {
                    TmxMapDocumentError::new(offset, format!("invalid property text: {error}"))
                })?,
            ),
            Event::CData(text) => text_value.push_str(
                &text.xml_content(XmlVersion::Implicit1_0).map_err(|error| {
                    TmxMapDocumentError::new(offset, format!("invalid property CDATA: {error}"))
                })?,
            ),
            Event::GeneralRef(reference) => {
                if let Some(character) = reference.resolve_char_ref().map_err(|error| {
                    TmxMapDocumentError::new(
                        offset,
                        format!("invalid property character reference: {error}"),
                    )
                })? {
                    text_value.push(character);
                } else {
                    let reference = reference.decode().map_err(|error| {
                        TmxMapDocumentError::new(
                            offset,
                            format!("invalid property reference: {error}"),
                        )
                    })?;
                    text_value.push(match reference.as_ref() {
                        "lt" => '<',
                        "gt" => '>',
                        "amp" => '&',
                        "apos" => '\'',
                        "quot" => '"',
                        _ => {
                            return Err(TmxMapDocumentError::new(
                                offset,
                                format!("unsupported property entity reference `&{reference};`"),
                            ));
                        }
                    });
                }
            }
            Event::Comment(_) => {}
            Event::End(end) if end.name().as_ref() == b"property" => return Ok(text_value),
            Event::Eof => {
                return Err(TmxMapDocumentError::new(
                    offset,
                    "unexpected end of XML before `property` closed",
                ));
            }
            _ => {
                return Err(TmxMapDocumentError::new(
                    property_offset,
                    "`property` value must contain text only",
                ));
            }
        }
    }
}

fn require_no_attributes(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
    element_name: &str,
) -> Result<(), TmxMapDocumentError> {
    let attributes = collect_document_attributes(reader, element, offset)?;
    if let Some(name) = attributes.keys().next() {
        Err(TmxMapDocumentError::new(
            offset,
            format!("unsupported `{element_name}` attribute `{name}`"),
        ))
    } else {
        Ok(())
    }
}

fn finite_document_f64(
    attributes: &std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<f64, TmxMapDocumentError> {
    let value = required_document_attribute(attributes, name, offset)?;
    let parsed = value.parse::<f64>().map_err(|_| {
        TmxMapDocumentError::new(
            offset,
            format!("invalid `{name}` attribute `{value}`; expected finite number"),
        )
    })?;
    if parsed.is_finite() {
        Ok(parsed)
    } else {
        Err(TmxMapDocumentError::new(
            offset,
            format!("invalid `{name}` attribute `{value}`; expected finite number"),
        ))
    }
}

fn optional_nonnegative_document_f64(
    attributes: &std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<f64, TmxMapDocumentError> {
    let Some(value) = attributes.get(name) else {
        return Ok(0.0);
    };
    let parsed = value.parse::<f64>().map_err(|_| {
        TmxMapDocumentError::new(
            offset,
            format!("invalid `{name}` attribute `{value}`; expected non-negative finite number"),
        )
    })?;
    if parsed.is_finite() && parsed >= 0.0 {
        Ok(parsed)
    } else {
        Err(TmxMapDocumentError::new(
            offset,
            format!("invalid `{name}` attribute `{value}`; expected non-negative finite number"),
        ))
    }
}

fn collect_document_attributes(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
) -> Result<std::collections::BTreeMap<String, String>, TmxMapDocumentError> {
    let mut attributes = std::collections::BTreeMap::new();
    let mut seen = HashSet::new();
    for attribute in element.attributes().with_checks(false) {
        let attribute = attribute.map_err(|error| {
            TmxMapDocumentError::new(offset, format!("invalid attribute: {error}"))
        })?;
        let name = str::from_utf8(attribute.key.as_ref())
            .map_err(|_| TmxMapDocumentError::new(offset, "attribute names must be UTF-8"))?;
        if !seen.insert(name.to_owned()) {
            return Err(TmxMapDocumentError::new(
                offset,
                format!("duplicate `{name}` attribute"),
            ));
        }
        let value = attribute
            .decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
            .map_err(|error| {
                TmxMapDocumentError::new(offset, format!("invalid `{name}` attribute: {error}"))
            })?
            .into_owned();
        attributes.insert(name.to_owned(), value);
    }
    Ok(attributes)
}

fn document_visibility(
    attributes: &std::collections::BTreeMap<String, String>,
    offset: u64,
) -> Result<bool, TmxMapDocumentError> {
    match attributes.get("visible").map(String::as_str) {
        None | Some("1") => Ok(true),
        Some("0") => Ok(false),
        Some(value) => Err(TmxMapDocumentError::new(
            offset,
            format!("invalid `visible` attribute `{value}`; expected `0` or `1`"),
        )),
    }
}

fn required_document_attribute<'a>(
    attributes: &'a std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<&'a str, TmxMapDocumentError> {
    attributes.get(name).map(String::as_str).ok_or_else(|| {
        TmxMapDocumentError::new(offset, format!("missing required `{name}` attribute"))
    })
}

fn positive_document_u32(
    attributes: &std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<u32, TmxMapDocumentError> {
    let value = required_document_attribute(attributes, name, offset)?;
    let parsed = value.parse::<u32>().map_err(|_| {
        TmxMapDocumentError::new(
            offset,
            format!("invalid `{name}` attribute `{value}`; expected u32"),
        )
    })?;
    if parsed == 0 {
        return Err(TmxMapDocumentError::new(
            offset,
            format!("invalid `{name}` attribute `0`; expected positive u32"),
        ));
    }
    Ok(parsed)
}

fn parse_map_attributes(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
    offset: u64,
) -> Result<TmxMapHeader, TmxHeaderError> {
    let mut attributes = std::collections::BTreeMap::new();
    let mut seen = HashSet::new();
    for attribute in element.attributes().with_checks(false) {
        let attribute = attribute
            .map_err(|error| TmxHeaderError::new(offset, format!("invalid attribute: {error}")))?;
        let name = str::from_utf8(attribute.key.as_ref())
            .map_err(|_| TmxHeaderError::new(offset, "attribute names must be UTF-8"))?;
        if !seen.insert(name.to_owned()) {
            return Err(TmxHeaderError::new(
                offset,
                format!("duplicate `{name}` attribute"),
            ));
        }
        let value = attribute
            .decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
            .map_err(|error| {
                TmxHeaderError::new(offset, format!("invalid `{name}` attribute: {error}"))
            })?
            .into_owned();
        attributes.insert(name.to_owned(), value);
    }

    let orientation = required(&attributes, "orientation", offset)?;
    if orientation != "orthogonal" {
        return Err(TmxHeaderError::new(
            offset,
            format!("unsupported orientation `{orientation}`; expected `orthogonal`"),
        ));
    }
    let infinite = attributes
        .get("infinite")
        .map(String::as_str)
        .unwrap_or("0");
    match infinite {
        "0" => {}
        "1" => return Err(TmxHeaderError::new(offset, "infinite maps are unsupported")),
        _ => {
            return Err(TmxHeaderError::new(
                offset,
                format!("invalid `infinite` attribute `{infinite}`; expected `0` or `1`"),
            ));
        }
    }

    Ok(TmxMapHeader {
        orientation: TmxOrientation::Orthogonal,
        width: positive_u32(&attributes, "width", offset)?,
        height: positive_u32(&attributes, "height", offset)?,
        tile_width: positive_u32(&attributes, "tilewidth", offset)?,
        tile_height: positive_u32(&attributes, "tileheight", offset)?,
    })
}

fn required<'a>(
    attributes: &'a std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<&'a str, TmxHeaderError> {
    attributes
        .get(name)
        .map(String::as_str)
        .ok_or_else(|| TmxHeaderError::new(offset, format!("missing required `{name}` attribute")))
}

fn positive_u32(
    attributes: &std::collections::BTreeMap<String, String>,
    name: &str,
    offset: u64,
) -> Result<u32, TmxHeaderError> {
    let value = required(attributes, name, offset)?;
    let parsed = value.parse::<u32>().map_err(|_| {
        TmxHeaderError::new(
            offset,
            format!("invalid `{name}` attribute `{value}`; expected u32"),
        )
    })?;
    if parsed == 0 {
        return Err(TmxHeaderError::new(
            offset,
            format!("invalid `{name}` attribute `0`; expected positive u32"),
        ));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use super::*;

    use crate::test_support::scenario_package_dir;
    use crate::tsx_metadata::parse_tsx_tileset_metadata;

    const VALID: &str = include_str!("../../../tests/fixtures/tmx-header/finite-orthogonal.tmx");

    fn invented_document(children: &str) -> String {
        format!(
            r#"<map orientation="orthogonal" width="9" height="7" tilewidth="32" tileheight="32">{children}</map>"#
        )
    }

    fn invented_path() -> ScenarioRelativePath {
        ScenarioRelativePath::try_from("media/maps/region/invented.tmx").unwrap()
    }

    /// Wraps a gameplay object layer in the groups the layout requires for its name.
    fn placed_object_layer(name: &str, xml: &str) -> String {
        match name {
            "portals" => format!(
                r#"<group id="90" name="Game Logic"><group id="91" name="Triggers">{xml}</group></group>"#
            ),
            "boss_enemy" => format!(
                r#"<group id="90" name="Game Logic"><group id="92" name="Spawn Points">{xml}</group></group>"#
            ),
            "item_boxes" => format!(r#"<group id="93" name="Environment">{xml}</group>"#),
            _ => xml.to_owned(),
        }
    }

    fn invented_tileset_metadata(tile_count: u32) -> TsxTilesetMetadata {
        let xml = format!(
            r#"<tileset tilewidth="1" tileheight="1" columns="1" tilecount="{tile_count}"><image source="invented.png" width="1" height="{tile_count}"/></tileset>"#
        );
        parse_tsx_tileset_metadata(
            &xml,
            &ScenarioRelativePath::try_from("media/tilesets/invented.tsx").unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn decodes_all_orthogonal_gid_flip_combinations_and_empty_tiles() {
        const GLOBAL_ID: u32 = 0x0012_3456;
        for (flags, horizontal, vertical, diagonal) in [
            (0, false, false, false),
            (TILED_HORIZONTAL_FLIP_FLAG, true, false, false),
            (TILED_VERTICAL_FLIP_FLAG, false, true, false),
            (
                TILED_HORIZONTAL_FLIP_FLAG | TILED_VERTICAL_FLIP_FLAG,
                true,
                true,
                false,
            ),
            (TILED_DIAGONAL_FLIP_FLAG, false, false, true),
            (
                TILED_HORIZONTAL_FLIP_FLAG | TILED_DIAGONAL_FLIP_FLAG,
                true,
                false,
                true,
            ),
            (
                TILED_VERTICAL_FLIP_FLAG | TILED_DIAGONAL_FLIP_FLAG,
                false,
                true,
                true,
            ),
            (
                TILED_HORIZONTAL_FLIP_FLAG | TILED_VERTICAL_FLIP_FLAG | TILED_DIAGONAL_FLIP_FLAG,
                true,
                true,
                true,
            ),
        ] {
            let raw_gid = GLOBAL_ID | flags;
            let gid = TmxTileGid::decode_orthogonal(raw_gid).unwrap();
            assert_eq!(gid.global_id(), GLOBAL_ID);
            assert_eq!(gid.flip_horizontally(), horizontal);
            assert_eq!(gid.flip_vertically(), vertical);
            assert_eq!(gid.flip_diagonally(), diagonal);
            assert!(!gid.is_empty());
            assert_eq!(gid.raw_gid(), raw_gid);
        }

        let empty = TmxTileGid::decode_orthogonal(0).unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.raw_gid(), 0);
    }

    #[test]
    fn rejects_tiled_120_degree_rotation_flag_for_orthogonal_gids() {
        for raw_gid in [
            TILED_120_DEGREE_ROTATION_FLAG | 1,
            TILED_120_DEGREE_ROTATION_FLAG | TILED_HORIZONTAL_FLIP_FLAG | 17,
        ] {
            assert_eq!(
                TmxTileGid::decode_orthogonal(raw_gid),
                Err(TmxTileGidError::Unsupported120DegreeRotation)
            );
        }
    }

    #[test]
    fn resolves_ordered_tileset_boundaries_to_typed_local_ids() {
        let document = parse_tmx_map_document(
            &invented_document(
                r#"<tileset firstgid="1" source="../../tilesets/ground.tsx"/><tileset firstgid="4" source="../../tilesets/walls.tsx"/>"#,
            ),
            &invented_path(),
        )
        .unwrap();
        let ground = invented_tileset_metadata(3);
        let walls = invented_tileset_metadata(2);
        let ranges = TmxTilesetRanges::try_new([
            (&document.external_tilesets()[0], &ground),
            (&document.external_tilesets()[1], &walls),
        ])
        .unwrap();

        for (raw_gid, expected_source, expected_local_id) in [
            (
                TILED_HORIZONTAL_FLIP_FLAG | 1,
                "media/tilesets/ground.tsx",
                0,
            ),
            (3, "media/tilesets/ground.tsx", 2),
            (4, "media/tilesets/walls.tsx", 0),
            (5, "media/tilesets/walls.tsx", 1),
        ] {
            let gid = TmxTileGid::decode_orthogonal(raw_gid).unwrap();
            let resolved = ranges.resolve(gid).unwrap().unwrap();
            assert_eq!(resolved.gid(), gid);
            assert_eq!(resolved.tileset().source().as_str(), expected_source);
            assert_eq!(resolved.local_id(), expected_local_id);
        }

        let flipped = ranges
            .resolve(TmxTileGid::decode_orthogonal(TILED_HORIZONTAL_FLIP_FLAG | 1).unwrap())
            .unwrap()
            .unwrap();
        assert!(flipped.gid().flip_horizontally());
    }

    #[test]
    fn treats_empty_gid_as_no_tile_without_requiring_a_tileset() {
        let ranges = TmxTilesetRanges::try_new([]).unwrap();
        for raw_gid in [0, TILED_HORIZONTAL_FLIP_FLAG | TILED_DIAGONAL_FLIP_FLAG] {
            let empty = TmxTileGid::decode_orthogonal(raw_gid).unwrap();
            assert!(empty.is_empty());
            assert_eq!(ranges.resolve(empty), Ok(None));
        }
    }

    #[test]
    fn rejects_gids_before_between_and_at_the_end_of_declared_ranges() {
        let document = parse_tmx_map_document(
            &invented_document(
                r#"<tileset firstgid="5" source="../../tilesets/ground.tsx"/><tileset firstgid="10" source="../../tilesets/walls.tsx"/>"#,
            ),
            &invented_path(),
        )
        .unwrap();
        let ground = invented_tileset_metadata(2);
        let walls = invented_tileset_metadata(3);
        let ranges = TmxTilesetRanges::try_new([
            (&document.external_tilesets()[0], &ground),
            (&document.external_tilesets()[1], &walls),
        ])
        .unwrap();

        for global_id in [1, 7, 9, 13] {
            let gid = TmxTileGid::decode_orthogonal(global_id).unwrap();
            assert_eq!(
                ranges.resolve(gid),
                Err(TmxGidResolutionError::UnmappedGlobalId(global_id))
            );
        }
    }

    #[test]
    fn rejects_unordered_overlapping_and_overflowing_tileset_ranges() {
        let document = parse_tmx_map_document(
            &invented_document(
                r#"<tileset firstgid="1" source="../../tilesets/ground.tsx"/><tileset firstgid="4" source="../../tilesets/walls.tsx"/>"#,
            ),
            &invented_path(),
        )
        .unwrap();
        let five_tiles = invented_tileset_metadata(5);
        let one_tile = invented_tileset_metadata(1);

        assert_eq!(
            TmxTilesetRanges::try_new([
                (&document.external_tilesets()[1], &one_tile),
                (&document.external_tilesets()[0], &one_tile),
            ])
            .unwrap_err(),
            TmxGidResolutionError::TilesetsNotStrictlyOrdered {
                previous_first_gid: 4,
                first_gid: 1,
            }
        );
        assert_eq!(
            TmxTilesetRanges::try_new([
                (&document.external_tilesets()[0], &five_tiles),
                (&document.external_tilesets()[1], &one_tile),
            ])
            .unwrap_err(),
            TmxGidResolutionError::OverlappingTilesets {
                previous_first_gid: 1,
                previous_exclusive_end: 6,
                first_gid: 4,
            }
        );

        let overflowing = parse_tmx_map_document(
            &invented_document(
                r#"<tileset firstgid="4294967295" source="../../tilesets/huge.tsx"/>"#,
            ),
            &invented_path(),
        )
        .unwrap();
        assert_eq!(
            TmxTilesetRanges::try_new([(&overflowing.external_tilesets()[0], &one_tile)])
                .unwrap_err(),
            TmxGidResolutionError::TilesetRangeOverflow {
                first_gid: u32::MAX,
                tile_count: 1,
            }
        );
    }

    #[test]
    fn parses_finite_orthogonal_header_without_interpreting_children() {
        assert_eq!(
            parse_tmx_map_header(VALID).unwrap(),
            TmxMapHeader {
                orientation: TmxOrientation::Orthogonal,
                width: 30,
                height: 20,
                tile_width: 32,
                tile_height: 32,
            }
        );
    }

    #[test]
    fn omitted_infinite_uses_tiled_finite_default() {
        let header = parse_tmx_map_header(
            r#"<map orientation="orthogonal" width="1" height="2" tilewidth="16" tileheight="24"/>"#,
        )
        .unwrap();
        assert_eq!(header.orientation(), TmxOrientation::Orthogonal);
        assert_eq!(header.width(), 1);
        assert_eq!(header.height(), 2);
        assert_eq!(header.tile_width(), 16);
        assert_eq!(header.tile_height(), 24);
    }

    #[test]
    fn rejects_missing_duplicate_malformed_and_invalid_header_attributes() {
        for (xml, expected) in [
            (
                r#"<map width="1" height="1" tilewidth="1" tileheight="1"/>"#,
                "missing required `orientation` attribute",
            ),
            (
                r#"<map orientation="orthogonal" orientation="isometric" width="1" height="1" tilewidth="1" tileheight="1"/>"#,
                "duplicate `orientation` attribute",
            ),
            (
                r#"<map orientation="orthogonal" width="many" height="1" tilewidth="1" tileheight="1"/>"#,
                "invalid `width` attribute `many`; expected u32",
            ),
            (
                r#"<map orientation="orthogonal" width="0" height="1" tilewidth="1" tileheight="1"/>"#,
                "invalid `width` attribute `0`; expected positive u32",
            ),
        ] {
            let error = parse_tmx_map_header(xml).unwrap_err();
            assert_eq!(error.offset(), 0);
            assert_eq!(error.detail, expected);
        }
    }

    #[test]
    fn rejects_non_orthogonal_and_infinite_maps() {
        for (xml, expected) in [
            (
                r#"<map orientation="isometric" width="1" height="1" tilewidth="1" tileheight="1"/>"#,
                "unsupported orientation `isometric`; expected `orthogonal`",
            ),
            (
                r#"<map orientation="orthogonal" width="1" height="1" tilewidth="1" tileheight="1" infinite="1"/>"#,
                "infinite maps are unsupported",
            ),
            (
                r#"<map orientation="orthogonal" width="1" height="1" tilewidth="1" tileheight="1" infinite="true"/>"#,
                "invalid `infinite` attribute `true`; expected `0` or `1`",
            ),
        ] {
            assert_eq!(parse_tmx_map_header(xml).unwrap_err().detail, expected);
        }
    }

    #[test]
    fn rejects_non_map_or_malformed_roots_with_a_byte_offset() {
        for xml in ["<tileset/>", "<map"] {
            let error = parse_tmx_map_header(xml).unwrap_err();
            assert_eq!(error.offset(), 0);
        }
    }

    #[test]
    fn document_owns_header_and_exact_ordered_normalized_external_tilesets() {
        let xml = invented_document(
            r#"
                <properties><property name="invented" value="ignored-for-now"/></properties>
                <tileset firstgid="1" source="../../tilesets/./ground.tsx"/>
                <group id="90" name="Game Logic"><group id="91" name="Triggers">
                    <objectgroup id="1" name="portals"/>
                </group></group>
                <tileset firstgid="257" source="../tilesets/../tilesets/walls.tsx"/>
            "#,
        );

        let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();
        assert_eq!(document.header().width(), 9);
        assert_eq!(document.header().height(), 7);
        assert_eq!(document.external_tilesets().len(), 2);
        assert_eq!(document.external_tilesets()[0].first_gid(), 1);
        assert_eq!(
            document.external_tilesets()[0].source().as_str(),
            "media/tilesets/ground.tsx"
        );
        assert_eq!(document.external_tilesets()[1].first_gid(), 257);
        assert_eq!(
            document.external_tilesets()[1].source().as_str(),
            "media/maps/tilesets/walls.tsx"
        );
        assert!(document.tile_layers().is_empty());
        assert_eq!(document.object_groups().len(), 1);
    }

    #[test]
    fn parses_direct_rectangle_groups_in_source_order_with_typed_properties() {
        let xml = invented_document(
            r#"
                <group id="90" name="Game Logic"><group id="91" name="Triggers">
                <objectgroup id="5" name="portals">
                    <object id="7" name="exit" x="-4.5" y="3.25" width="12" height="0.5">
                        <properties>
                            <property name="target_map" value="next_map"/>
                            <property name="target_position_x" type="int" value="-7"/>
                            <property name="target_position_y" type="int">12</property>
                        </properties>
                    </object>
                    <object id="8" x="5" y="6"/>
                </objectgroup>
                </group><group id="92" name="Spawn Points">
                <objectgroup id="6" name="boss_enemy">
                    <object id="9" name="boss" x="32" y="64" width="32" height="32"/>
                </objectgroup>
                </group></group>
            "#,
        );
        let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();

        assert_eq!(document.object_groups().len(), 2);
        let portals = &document.object_groups()[0];
        assert_eq!((portals.id(), portals.name()), (5, "portals"));
        assert_eq!(portals.objects().len(), 2);
        let portal = &portals.objects()[0];
        assert_eq!((portal.id(), portal.name()), (7, Some("exit")));
        assert_eq!(
            (portal.x(), portal.y(), portal.width(), portal.height()),
            (-4.5, 3.25, 12.0, 0.5)
        );
        assert_eq!(portal.properties().len(), 3);
        assert_eq!(
            portal.properties()[0],
            TmxProperty {
                name: "target_map".to_owned(),
                value: TmxPropertyValue::String("next_map".to_owned()),
            }
        );
        assert_eq!(
            portal.properties()[1],
            TmxProperty {
                name: "target_position_x".to_owned(),
                value: TmxPropertyValue::Integer(-7),
            }
        );
        assert_eq!(
            portal.properties()[2],
            TmxProperty {
                name: "target_position_y".to_owned(),
                value: TmxPropertyValue::Integer(12),
            }
        );

        let zero_sized = &portals.objects()[1];
        assert_eq!(zero_sized.name(), None);
        assert_eq!((zero_sized.width(), zero_sized.height()), (0.0, 0.0));
        assert!(zero_sized.properties().is_empty());
        assert_eq!(document.object_groups()[1].name(), "boss_enemy");
    }

    #[test]
    fn object_group_offsets_normalize_rectangle_and_tile_object_positions() {
        for (group_name, gid) in [
            ("portals", ""),
            ("boss_enemy", ""),
            ("item_boxes", r#"gid="1""#),
        ] {
            for (attributes, dx, dy) in [
                ("", 0.0, 0.0),
                (r#"offsetx="0" offsety="0""#, 0.0, 0.0),
                (r#"offsetx="670" offsety="-228.667""#, 670.0, -228.667),
                (r#"offsetx="-1.5""#, -1.5, 0.0),
                (r#"offsety="2.25""#, 0.0, 2.25),
            ] {
                let xml = invented_document(&placed_object_layer(
                    group_name,
                    &format!(
                        r#"<objectgroup id="1" name="{group_name}" {attributes}>
                        <object id="1" x="32" y="64" width="32" height="16" {gid}>
                            <properties>
                                <property name="target_map" value="next_map"/>
                                <property name="target_position_x" type="int" value="3"/>
                                <property name="target_position_y" type="int" value="4"/>
                            </properties>
                        </object>
                        <object id="2" x="-4" y="8" {gid}/>
                    </objectgroup>"#,
                    ),
                ));
                let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();
                let objects = document.object_groups()[0].objects();
                assert_eq!((objects[0].x(), objects[0].y()), (32.0 + dx, 64.0 + dy));
                assert_eq!((objects[1].x(), objects[1].y()), (-4.0 + dx, 8.0 + dy));
                assert_eq!((objects[0].width(), objects[0].height()), (32.0, 16.0));
                assert_eq!(objects[0].properties()[0].name(), "target_map");
                assert_eq!(
                    objects[0].properties()[1].value(),
                    &TmxPropertyValue::Integer(3)
                );
                assert_eq!(objects[0].gid().is_some(), group_name == "item_boxes");
            }
        }
    }

    #[test]
    fn rejects_invalid_object_group_offsets_even_on_empty_groups() {
        for attribute in ["offsetx", "offsety"] {
            for value in ["", "bad", "NaN", "inf", "-inf", "1e309"] {
                for children in ["/>", "></objectgroup>"] {
                    let xml = invented_document(&format!(
                        r#"<objectgroup id="1" name="portals" {attribute}="{value}"{children}"#,
                    ));
                    let error = parse_tmx_map_document(&xml, &invented_path()).unwrap_err();
                    assert!(
                        error
                            .detail
                            .contains(&format!("invalid `{attribute}` attribute"))
                    );
                }
            }
            let coordinate = if attribute == "offsetx" { "x" } else { "y" };
            let other = if coordinate == "x" { "y" } else { "x" };
            let xml = invented_document(&placed_object_layer(
                "portals",
                &format!(
                    r#"<objectgroup id="1" name="portals" {attribute}="1e308"><object id="1" {coordinate}="1e308" {other}="0"/></objectgroup>"#,
                ),
            ));
            let error = parse_tmx_map_document(&xml, &invented_path()).unwrap_err();
            assert!(error.detail.contains("position overflows"));
        }
    }

    #[test]
    fn object_visibility_preserves_gameplay_objects_and_properties() {
        let xml = |group_visibility: &str, object_visibility: &str| {
            invented_document(&format!(
                r#"<group id="90" name="Game Logic"><group id="91" name="Triggers">
                <objectgroup id="1" name="portals" {group_visibility}>
                    <object id="1" x="32" y="64" width="32" height="16" {object_visibility}>
                        <properties>
                            <property name="target_map" value="town"/>
                            <property name="target_position_x" type="int" value="3"/>
                            <property name="target_position_y" type="int" value="4"/>
                        </properties>
                    </object>
                    <object id="2" x="0" y="0" {object_visibility}/>
                </objectgroup>
                </group><group id="92" name="Spawn Points">
                <objectgroup id="2" name="boss_enemy" {group_visibility}/>
                </group></group>"#,
            ))
        };
        let expected = parse_tmx_map_document(&xml("", ""), &invented_path()).unwrap();
        for group_visibility in ["", r#"visible="0""#, r#"visible="1""#] {
            for object_visibility in ["", r#"visible="0""#, r#"visible="1""#] {
                let document = parse_tmx_map_document(
                    &xml(group_visibility, object_visibility),
                    &invented_path(),
                )
                .unwrap();
                assert_eq!(document.object_groups(), expected.object_groups());
            }
        }
    }

    #[test]
    fn rejects_invalid_object_visibility() {
        for value in ["", "true", "false", "2", "-1", "0.0"] {
            for children in [
                format!(r#"<objectgroup id="1" name="portals" visible="{value}"/>"#),
                format!(
                    r#"<objectgroup id="1" name="portals"><object id="1" x="0" y="0" visible="{value}"/></objectgroup>"#
                ),
            ] {
                let error = parse_tmx_map_document(&invented_document(&children), &invented_path())
                    .unwrap_err();
                assert_eq!(
                    error.detail,
                    format!("invalid `visible` attribute `{value}`; expected `0` or `1`")
                );
            }
        }
    }

    #[test]
    fn parses_string_float_and_boolean_property_sources_without_coercion() {
        let xml = invented_document(
            r#"
                <group id="90" name="Game Logic"><group id="92" name="Spawn Points">
                <objectgroup id="1" name="boss_enemy">
                    <object id="1" x="0" y="0">
                        <properties>
                            <property name="implicit_empty"/>
                            <property name="explicit_string" type="string">hello &amp; goodbye</property>
                            <property name="float_value" type="float" value="-1.25"/>
                            <property name="bool_true" type="bool">true</property>
                            <property name="bool_false" type="bool" value="false"/>
                        </properties>
                    </object>
                </objectgroup>
                </group></group>
            "#,
        );
        let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();
        let properties = document.object_groups()[0].objects()[0].properties();
        assert_eq!(
            properties.iter().map(TmxProperty::name).collect::<Vec<_>>(),
            [
                "implicit_empty",
                "explicit_string",
                "float_value",
                "bool_true",
                "bool_false",
            ]
        );
        assert_eq!(
            properties[0].value(),
            &TmxPropertyValue::String(String::new())
        );
        assert_eq!(
            properties[1].value(),
            &TmxPropertyValue::String("hello & goodbye".to_owned())
        );
        assert_eq!(properties[2].value(), &TmxPropertyValue::Float(-1.25));
        assert_eq!(properties[3].value(), &TmxPropertyValue::Boolean(true));
        assert_eq!(properties[4].value(), &TmxPropertyValue::Boolean(false));
    }

    #[test]
    fn rejects_invalid_typed_property_forms_and_values() {
        for (property, expected) in [
            (
                r#"<property value="x"/>"#,
                "missing required `name` attribute",
            ),
            (r#"<property name=" "/>"#, "property name must not be empty"),
            (
                r#"<property name="x" invented="no"/>"#,
                "unsupported `property` attribute `invented`",
            ),
            (
                r##"<property name="x" type="color" value="#ffffff"/>"##,
                "unsupported property type `color`",
            ),
            (
                r#"<property name="x" type="int" value="1.0"/>"#,
                "invalid integer value `1.0`",
            ),
            (
                r#"<property name="x" type="float" value="NaN"/>"#,
                "invalid finite float value `NaN`",
            ),
            (
                r#"<property name="x" type="float" value="inf"/>"#,
                "invalid finite float value `inf`",
            ),
            (
                r#"<property name="x" type="bool" value="1"/>"#,
                "invalid boolean value `1`",
            ),
            (
                r#"<property name="x" type="bool" value="TRUE"/>"#,
                "invalid boolean value `TRUE`",
            ),
            (
                r#"<property name="x" type="int"/>"#,
                "type `int` requires a value",
            ),
            (
                r#"<property name="x" value="attribute">text</property>"#,
                "either the `value` attribute or text, not both",
            ),
        ] {
            let xml = invented_document(&format!(
                r#"<objectgroup id="1" name="boss_enemy"><object id="1" x="0" y="0"><properties>{property}</properties></object></objectgroup>"#
            ));
            let error = parse_tmx_map_document(&xml, &invented_path()).unwrap_err();
            assert!(
                error.detail.contains(expected),
                "{property}: expected {expected:?}, got {error:?}"
            );
        }

        let duplicate = invented_document(
            r#"<objectgroup id="1" name="boss_enemy"><object id="1" x="0" y="0"><properties><property name="same"/><property name="same" value="again"/></properties></object></objectgroup>"#,
        );
        assert_eq!(
            parse_tmx_map_document(&duplicate, &invented_path())
                .unwrap_err()
                .detail,
            "duplicate property name `same`"
        );
    }

    #[test]
    fn rejects_incomplete_or_mistyped_property_bearing_portals() {
        for properties in [
            r#"<property name="target_map" value="next"/>"#,
            r#"<property name="target_map" type="int" value="1"/><property name="target_position_x" type="int" value="2"/><property name="target_position_y" type="int" value="3"/>"#,
            r#"<property name="target_map" value="next"/><property name="target_position_x" value="2"/><property name="target_position_y" type="int" value="3"/>"#,
            r#"<property name="target_map" value="next"/><property name="target_position_x" type="int" value="2"/><property name="invented" type="int" value="3"/>"#,
        ] {
            let xml = invented_document(&format!(
                r#"<objectgroup id="1" name="portals"><object id="1" x="0" y="0"><properties>{properties}</properties></object></objectgroup>"#
            ));
            assert!(
                parse_tmx_map_document(&xml, &invented_path())
                    .unwrap_err()
                    .detail
                    .contains("must have exactly string `target_map` and integer")
            );
        }
    }

    #[test]
    fn rejects_unsupported_object_geometry_and_attributes() {
        for child in [
            "<point/>",
            "<ellipse/>",
            "<polygon points=\"0,0 1,1\"/>",
            "<polyline points=\"0,0 1,1\"/>",
            "<text>invented</text>",
        ] {
            let xml = invented_document(&format!(
                r#"<objectgroup id="1" name="portals"><object id="1" x="0" y="0">{child}</object></objectgroup>"#
            ));
            let error = parse_tmx_map_document(&xml, &invented_path()).unwrap_err();
            assert!(
                error.detail.contains("unsupported rectangle-object child"),
                "{child}: {error:?}"
            );
        }

        for attribute in [
            r#"gid="1""#,
            r#"template="invented.tx""#,
            r#"rotation="90""#,
            r#"class="Invented""#,
        ] {
            let xml = invented_document(&format!(
                r#"<objectgroup id="1" name="portals"><object id="1" x="0" y="0" {attribute}/></objectgroup>"#
            ));
            let error = parse_tmx_map_document(&xml, &invented_path()).unwrap_err();
            assert!(
                error
                    .detail
                    .contains("unsupported rectangle `object` attribute"),
                "{attribute}: {error:?}"
            );
        }
    }

    #[test]
    fn rejects_nested_object_structures_and_unknown_groups() {
        for (children, expected) in [
            (
                r#"<wrapper><objectgroup id="1" name="portals"/></wrapper>"#,
                "`objectgroup` must be a direct child of `map` or of a layer `group`",
            ),
            (
                r#"<objectgroup id="1" name="portals"><objectgroup id="2" name="boss_enemy"/></objectgroup>"#,
                "unsupported `objectgroup` child in `objectgroup`",
            ),
            (
                r#"<object id="1" x="0" y="0"/>"#,
                "`object` must be a direct child of `objectgroup`",
            ),
            (
                r#"<objectgroup id="1" name="invented"/>"#,
                "unsupported object-group name `invented`",
            ),
        ] {
            let error =
                parse_tmx_map_document(&invented_document(children), &invented_path()).unwrap_err();
            assert_eq!(error.detail, expected, "{children}");
        }
    }

    fn grouped_layer(id: u32, name: &str, visible: bool) -> String {
        let visible = if visible { "" } else { r#" visible="0""# };
        let csv = vec![["0"; 9].join(","); 7].join(",\n");
        format!(
            r#"<layer id="{id}" name="{name}" width="9" height="7"{visible}><data encoding="csv">{csv}</data></layer>"#
        )
    }

    fn grouped_children() -> String {
        format!(
            concat!(
                r#"<group id="20" name="Game Logic">{collision}"#,
                r#"<group id="21" name="Triggers"><objectgroup id="30" name="portals"/></group>"#,
                r#"<group id="22" name="Spawn Points">{spawn}<objectgroup id="32" name="boss_enemy"/></group>"#,
                r#"</group>"#,
                r#"<group id="23" name="Ground">{base}{variation}{features}{details}</group>"#,
                r#"<group id="24" name="Environment" locked="1">{shadows}{structures}{objects}<objectgroup id="31" name="item_boxes"/></group>"#,
                r#"<group id="25" name="Occlusion" visible="0">{y_sorted}</group>"#,
            ),
            collision = grouped_layer(1, "Collision", false),
            spawn = grouped_layer(2, "spawn_tile", false),
            base = grouped_layer(3, "Base", true),
            variation = grouped_layer(4, "Variation", true),
            features = grouped_layer(5, "Features", true),
            details = grouped_layer(6, "Details", true),
            shadows = grouped_layer(7, "Shadows", true),
            structures = grouped_layer(8, "Structures", true),
            objects = grouped_layer(9, "Objects", true),
            y_sorted = grouped_layer(10, "y-sorted", true),
        )
    }

    #[test]
    fn sortable_art_layers_can_share_groups_with_fixed_art() {
        let children = grouped_children()
            .replace(
                "<objectgroup id=\"31\"",
                &format!(
                    "{}{}<objectgroup id=\"31\"",
                    grouped_layer(11, "Architecture-sortable", true),
                    grouped_layer(12, "Decoration-sortable", true),
                ),
            )
            .replace("name=\"y-sorted\"", "name=\"Structures-sortable\"");
        let document =
            parse_tmx_map_document(&invented_document(&children), &invented_path()).unwrap();
        let sortable = document
            .tile_layers_with_role(TmxLayerRole::SortableArt)
            .map(|(_, layer)| layer.name())
            .collect::<Vec<_>>();
        assert_eq!(
            sortable,
            [
                "Architecture-sortable",
                "Decoration-sortable",
                "Structures-sortable"
            ]
        );
        assert!(
            document
                .tile_layer_with_role(TmxLayerRole::Structures)
                .is_some()
        );
    }

    #[test]
    fn parses_grouped_layout_roles_paths_and_inherited_visibility() {
        let document =
            parse_tmx_map_document(&invented_document(&grouped_children()), &invented_path())
                .unwrap();
        let roles: Vec<_> = document
            .tile_layers()
            .iter()
            .map(|layer| layer.role().unwrap())
            .collect();
        assert_eq!(roles, TmxLayerRole::ALL);
        let y_sorted = document
            .tile_layer_with_role(TmxLayerRole::YSorted)
            .unwrap();
        assert_eq!(y_sorted.group_path(), ["Occlusion"]);
        assert!(!y_sorted.visible(), "a hidden group hides its layers");
        assert!(
            document
                .tile_layer_with_role(TmxLayerRole::Objects)
                .unwrap()
                .visible()
        );
        let spawn = document
            .tile_layer_with_role(TmxLayerRole::SpawnTile)
            .unwrap();
        assert_eq!(spawn.group_path(), ["Game Logic", "Spawn Points"]);
        let groups: Vec<_> = document
            .object_groups()
            .iter()
            .map(|group| {
                (
                    group.name(),
                    group.group_path().join("/"),
                    group.tile_layer_index(),
                )
            })
            .collect();
        assert_eq!(
            groups,
            [
                ("portals", "Game Logic/Triggers".to_owned(), 1),
                ("boss_enemy", "Game Logic/Spawn Points".to_owned(), 2),
                ("item_boxes", "Environment".to_owned(), 9),
            ]
        );
    }

    #[test]
    fn rejects_flat_layers_at_the_map_root() {
        for name in [
            "collision",
            "ground",
            "terrain",
            "architecture",
            "decoration",
            "foreground",
            "Base",
        ] {
            let error = parse_tmx_map_document(
                &invented_document(&grouped_layer(1, name, true)),
                &invented_path(),
            )
            .unwrap_err();
            assert!(
                error.to_string().contains(&format!(
                    "map has tile layer `{name}` at `map root`; expected a layout layer"
                )),
                "{name}: {error}"
            );
        }
    }

    #[test]
    fn rejects_invalid_grouped_layouts() {
        let base = grouped_layer(1, "Base", true);
        let y_sorted = grouped_layer(2, "y-sorted", true);
        for (children, expected) in [
            (
                format!(
                    r#"{}<group id="9" name="Ground">{base}</group>"#,
                    grouped_layer(3, "ground", true)
                ),
                "map has tile layer `ground` at `map root`; expected a layout layer",
            ),
            (
                format!(r#"<group id="9" name="Environment">{base}</group>"#),
                "map has tile layer `Base` at `Environment`; expected a layout layer",
            ),
            (
                format!(
                    r#"<group id="8" name="Occlusion">{y_sorted}</group><group id="9" name="Ground">{base}</group>"#
                ),
                "map has tile layer `Base` after `y-sorted`; expected layout order",
            ),
            (
                format!(
                    r#"<group id="9" name="Ground">{base}</group><objectgroup id="5" name="portals"/>"#
                ),
                "map has object layer `portals` at `map root`; expected `Game Logic/Triggers`",
            ),
            (
                r#"<group id="9" name="Scenery"/>"#.to_owned(),
                "unsupported layer group `Scenery`",
            ),
            (
                r#"<group id="9" name="Ground"><group id="10" name="Triggers"/></group>"#
                    .to_owned(),
                "unsupported layer group `Ground/Triggers`",
            ),
            (
                r#"<group id="9" name="Ground" offsetx="4"/>"#.to_owned(),
                "unsupported layer `group` attribute `offsetx`",
            ),
            (
                r#"<group id="9" name="Ground" opacity="0.5"/>"#.to_owned(),
                "unsupported layer `group` attribute `opacity`",
            ),
        ] {
            let error = parse_tmx_map_document(&invented_document(&children), &invented_path())
                .unwrap_err();
            assert_eq!(error.detail, expected, "{children}");
        }
    }

    #[test]
    fn rejects_duplicate_object_group_and_object_identities() {
        for (children, expected) in [
            (
                r#"<objectgroup id="1" name="portals"/><objectgroup id="1" name="boss_enemy"/>"#,
                "duplicate object-group ID 1",
            ),
            (
                r#"<objectgroup id="1" name="portals"/><objectgroup id="2" name="portals"/>"#,
                "duplicate object-group name `portals`",
            ),
            (
                r#"<objectgroup id="1" name="portals"><object id="7" x="0" y="0"/></objectgroup><objectgroup id="2" name="boss_enemy"><object id="7" x="1" y="1"/></objectgroup>"#,
                "duplicate object ID 7",
            ),
        ] {
            let error =
                parse_tmx_map_document(&invented_document(children), &invented_path()).unwrap_err();
            assert_eq!(error.detail, expected, "{children}");
        }
    }

    #[test]
    fn rejects_malformed_duplicate_and_invalid_object_attributes() {
        for (children, expected) in [
            (
                r#"<objectgroup id="1" id="2" name="portals"/>"#,
                "duplicate `id` attribute",
            ),
            (
                r#"<objectgroup id="1" name="portals"><object id="1" id="2" x="0" y="0"/></objectgroup>"#,
                "duplicate `id` attribute",
            ),
            (
                r#"<objectgroup id="1" name="portals"><object id="1" x="0" y="0"><properties><property name="a" name="b"/></properties></object></objectgroup>"#,
                "duplicate `name` attribute",
            ),
            (
                r#"<objectgroup name="portals"/>"#,
                "missing required `id` attribute",
            ),
            (
                r#"<objectgroup id="1" name="portals"><object x="0" y="0"/></objectgroup>"#,
                "missing required `id` attribute",
            ),
            (
                r#"<objectgroup id="1" name="portals"><object id="1" y="0"/></objectgroup>"#,
                "missing required `x` attribute",
            ),
            (
                r#"<objectgroup id="1" name="portals"><object id="1" x="NaN" y="0"/></objectgroup>"#,
                "invalid `x` attribute `NaN`; expected finite number",
            ),
            (
                r#"<objectgroup id="1" name="portals"><object id="1" x="0" y="0" width="-1"/></objectgroup>"#,
                "invalid `width` attribute `-1`; expected non-negative finite number",
            ),
        ] {
            let error =
                parse_tmx_map_document(&invented_document(children), &invented_path()).unwrap_err();
            assert_eq!(error.detail, expected, "{children}");
            assert!(error.offset() <= children.len() as u64 + 100);
        }
    }

    #[test]
    fn parses_finite_csv_tile_layers_in_source_order_with_decoded_gids() {
        let xml = r#"
            <map orientation="orthogonal" width="3" height="2" tilewidth="32" tileheight="32">
                <group id="20" name="Ground">
                <layer id="7" name="Base" width="3" height="2" visible="0">
                    <data encoding="csv">
                        0,1,2147483650,
                        3,4,4026531839
                    </data>
                </layer>
                </group>
                <group id="21" name="Environment">
                <layer id="8" name="Objects" width="3" height="2">
                    <data encoding="csv"><![CDATA[
                        6,5,4,
                        3,2,1
                    ]]></data>
                </layer>
                </group>
            </map>
        "#;

        let document = parse_tmx_map_document(xml, &invented_path()).unwrap();
        assert_eq!(document.tile_layers().len(), 2);
        let ground = &document.tile_layers()[0];
        assert_eq!(ground.id(), 7);
        assert_eq!(ground.name(), "Base");
        assert_eq!(ground.width(), 3);
        assert_eq!(ground.height(), 2);
        assert!(!ground.visible());
        assert_eq!(
            ground
                .gids()
                .iter()
                .copied()
                .map(TmxTileGid::raw_gid)
                .collect::<Vec<_>>(),
            &[0, 1, 2_147_483_650, 3, 4, 4_026_531_839]
        );
        let horizontal = ground.gid_at(2, 0).unwrap();
        assert_eq!(horizontal.global_id(), 2);
        assert!(horizontal.flip_horizontally());
        assert!(!horizontal.flip_vertically());
        assert!(!horizontal.flip_diagonally());
        assert_eq!(
            ground.gid_at(2, 1).map(TmxTileGid::raw_gid),
            Some(4_026_531_839)
        );
        assert_eq!(ground.gid_at(3, 1), None);
        assert_eq!(ground.gid_at(0, 2), None);
        assert_eq!(document.tile_layers()[1].name(), "Objects");
        assert!(document.tile_layers()[1].visible());
        assert_eq!(
            document.tile_layers()[1]
                .gids()
                .iter()
                .map(|gid| gid.global_id())
                .collect::<Vec<_>>(),
            &[6, 5, 4, 3, 2, 1]
        );
    }

    #[test]
    fn rejects_invalid_layer_shape_and_csv_encoding() {
        let cases = [
            (
                r#"<layer id="1" width="3" height="2"><data encoding="csv">0,0,0,
0,0,0</data></layer>"#,
                "missing required `name` attribute",
            ),
            (
                r#"<layer id="1" name="ground" width="2" height="2"><data encoding="csv">0,0,
0,0</data></layer>"#,
                "dimensions 2x2 do not match map dimensions 3x2",
            ),
            (
                r#"<layer id="1" name="ground" width="3" height="2"/>"#,
                "must contain one CSV `data` element",
            ),
            (
                r#"<layer id="1" name="ground" width="3" height="2" visible="false"><data encoding="csv">0,0,0,
0,0,0</data></layer>"#,
                "invalid `visible` attribute `false`; expected `0` or `1`",
            ),
            (
                r#"<layer id="1" name="ground" width="3" height="2"><data encoding="base64">AAAA</data></layer>"#,
                "unsupported tile data encoding `base64`",
            ),
            (
                r#"<layer id="1" name="ground" width="3" height="2"><data encoding="csv" compression="gzip">0,0,0,
0,0,0</data></layer>"#,
                "compression `gzip` is unsupported",
            ),
        ];

        for (layer, expected) in cases {
            let xml = format!(
                r#"<map orientation="orthogonal" width="3" height="2" tilewidth="32" tileheight="32">{layer}</map>"#
            );
            let error = parse_tmx_map_document(&xml, &invented_path()).unwrap_err();
            assert!(
                error.detail.contains(expected),
                "expected {expected:?}, got {error:?}"
            );
        }
    }

    #[test]
    fn rejects_wrong_csv_row_column_counts_and_invalid_gids() {
        for (csv, expected) in [
            ("0,0,0", "has 1 CSV rows; expected 2"),
            ("0,0,\n0,0,0", "CSV row 1 has 2 columns; expected 3"),
            ("0,0,0,0,\n0,0,0", "CSV row 1 has 4 columns; expected 3"),
            (
                "0,-1,0,\n0,0,0",
                "invalid GID `-1` at row 1, column 2; expected u32",
            ),
            (
                "0,,0,\n0,0,0",
                "invalid GID `` at row 1, column 2; expected u32",
            ),
            (
                "0,268435457,0,\n0,0,0",
                "unsupported 120-degree rotation flag at row 1, column 2",
            ),
        ] {
            let xml = format!(
                r#"<map orientation="orthogonal" width="3" height="2" tilewidth="32" tileheight="32"><layer id="1" name="ground" width="3" height="2"><data encoding="csv">{csv}</data></layer></map>"#
            );
            let error = parse_tmx_map_document(&xml, &invented_path()).unwrap_err();
            assert!(
                error.detail.contains(expected),
                "expected {expected:?}, got {error:?}"
            );
        }
    }

    #[test]
    fn header_only_api_still_ignores_all_child_content() {
        let xml = invented_document(r#"<group><tileset firstgid="0"/></group><malformed"#);
        let header = parse_tmx_map_header(&xml).unwrap();
        assert_eq!(header.width(), 9);
        assert_eq!(header.height(), 7);
        assert!(parse_tmx_map_document(&xml, &invented_path()).is_err());
    }

    #[test]
    fn rejects_missing_empty_duplicate_malformed_and_inline_attributes() {
        for (tileset, expected) in [
            (
                r#"<tileset source="../../tilesets/a.tsx"/>"#,
                "missing required `firstgid` attribute",
            ),
            (
                r#"<tileset firstgid="1"/>"#,
                "inline `tileset` without `source` is unsupported",
            ),
            (
                r#"<tileset firstgid="0" source="../../tilesets/a.tsx"/>"#,
                "expected positive u32",
            ),
            (
                r#"<tileset firstgid="many" source="../../tilesets/a.tsx"/>"#,
                "expected u32",
            ),
            (
                r#"<tileset firstgid="1" source=""/>"#,
                "invalid `source` attribute",
            ),
            (
                r#"<tileset firstgid="1" source="   "/>"#,
                "TSX path must not be empty",
            ),
            (
                r#"<tileset firstgid="1" source="../../tilesets/a.tsj"/>"#,
                "expected a `.tsx` path",
            ),
            (
                r#"<tileset firstgid="1" firstgid="2" source="../../tilesets/a.tsx"/>"#,
                "duplicate `firstgid` attribute",
            ),
            (
                r#"<tileset firstgid="1" source="../../tilesets/a.tsx" invented="no"/>"#,
                "unsupported `tileset` attribute `invented`",
            ),
        ] {
            let error =
                parse_tmx_map_document(&invented_document(tileset), &invented_path()).unwrap_err();
            assert!(
                error.detail.contains(expected),
                "{tileset}: expected {expected:?}, got {error:?}"
            );
        }

        let malformed =
            invented_document(r#"<tileset firstgid="1" source="../../tilesets/a.tsx></tileset>"#);
        assert!(parse_tmx_map_document(&malformed, &invented_path()).is_err());
    }

    #[test]
    fn rejects_unsafe_external_sources_before_any_filesystem_lookup() {
        for source in [
            "/absolute.tsx",
            "C:/tiles.tsx",
            "https://example.invalid/tiles.tsx",
            "..\\tilesets\\walls.tsx",
            "../../../../outside.tsx",
        ] {
            let xml = invented_document(&format!(r#"<tileset firstgid="1" source="{source}"/>"#));
            let error = parse_tmx_map_document(&xml, &invented_path()).unwrap_err();
            assert!(
                error.detail.contains("invalid `source` attribute"),
                "{source}"
            );
        }

        let wrong_owner = ScenarioRelativePath::try_from("media/maps/invented.xml").unwrap();
        let error = parse_tmx_map_document(&invented_document(""), &wrong_owner).unwrap_err();
        assert_eq!(
            error.detail,
            "logical owner path must identify a `.tmx` file"
        );
        assert_eq!(error.offset(), 0);
    }

    #[test]
    fn rejects_nested_nonempty_duplicate_and_nonincreasing_tilesets() {
        for (children, expected) in [
            (
                r#"<group id="1" name="Ground"><tileset firstgid="1" source="../../tilesets/a.tsx"/></group>"#,
                "must be a direct child",
            ),
            (
                r#"<tileset firstgid="1" source="../../tilesets/a.tsx"></tileset>"#,
                "must be an empty element",
            ),
            (
                r#"<tileset firstgid="1" source="../../tilesets/a.tsx"/><tileset firstgid="1" source="../../tilesets/b.tsx"/>"#,
                "duplicate `firstgid` 1",
            ),
            (
                r#"<tileset firstgid="9" source="../../tilesets/a.tsx"/><tileset firstgid="8" source="../../tilesets/b.tsx"/>"#,
                "must be greater than preceding",
            ),
            (
                r#"<tileset firstgid="1" source="../../tilesets/a.tsx"/><tileset firstgid="2" source="../../tilesets/./a.tsx"/>"#,
                "duplicate external tileset source",
            ),
        ] {
            let error =
                parse_tmx_map_document(&invented_document(children), &invented_path()).unwrap_err();
            assert!(
                error.detail.contains(expected),
                "expected {expected:?}, got {error:?}"
            );
            assert!(error.offset() > 0);
        }
    }

    #[test]
    fn audits_every_shipped_tmx_header() {
        let maps = scenario_package_dir().join("media/maps");
        let mut files = fs::read_dir(Path::new(&maps))
            .expect("TMX map directory should be readable")
            .map(|entry| entry.expect("directory entry should be readable").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "tmx"))
            .collect::<Vec<_>>();
        files.sort();

        for path in &files {
            let xml = fs::read_to_string(path).expect("TMX file should be readable");
            parse_tmx_map_header(&xml)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        }

        assert_eq!(files.len(), 93);
    }

    #[test]
    fn y_sorted_cell_baselines_validate_coordinates_and_offsets() {
        let xml = |property: &str| {
            invented_document(&format!(
                r#"<group id="20" name="Occlusion"><layer id="1" name="y-sorted" width="3" height="2"><properties>{property}</properties><data encoding="csv">1,1,0,
0,1,0</data></layer></group>"#
            )).replace(r#"width="9" height="7""#, r#"width="3" height="2""#)
        };
        let document = parse_tmx_map_document(
            &xml(r#"<property name="sort_base_y_overrides" value="0,0:96 1,0:64 1,1:0"/>"#),
            &invented_path(),
        )
        .unwrap();
        let layer = &document.tile_layers()[0];
        assert_eq!(layer.sort_base_y_at(0, 0), Some(96));
        assert_eq!(layer.sort_base_y_at(1, 0), Some(64));
        assert_eq!(layer.sort_base_y_at(1, 1), Some(0));
        assert_eq!(layer.sort_base_y_at(0, 1), None);
        let document = parse_tmx_map_document(&xml(""), &invented_path()).unwrap();
        assert_eq!(document.tile_layers()[0].sort_base_y_at(0, 0), None);
        for entry in [
            "0,0:-1",
            "0,0:4294967296",
            "3,0:64",
            "0,2:64",
            "0,0:64 0,0:96",
            "0:64",
            "0,0",
            "x,0:64",
        ] {
            let property = format!(r#"<property name="sort_base_y_overrides" value="{entry}"/>"#);
            assert!(
                parse_tmx_map_document(&xml(&property), &invented_path()).is_err(),
                "{entry}"
            );
        }
        assert!(
            parse_tmx_map_document(
                &xml(r#"<property name="sort_base_y_overrides" type="int" value="96"/>"#),
                &invented_path()
            )
            .is_err()
        );
    }

    #[test]
    fn erasing_y_sorted_tiles_leaves_harmless_baseline_properties() {
        let original = invented_document(
            r#"<group id="20" name="Occlusion"><layer id="1" name="y-sorted" width="3" height="2">
<properties><property name="sort_base_y_overrides" value="0,0:96 1,0:64 2,0:32"/></properties>
<data encoding="csv">1,1,1,
0,0,0</data></layer></group>"#,
        )
        .replace(r#"width="9" height="7""#, r#"width="3" height="2""#);
        let edited = original.replace("1,1,1,", "0,1,0,");
        let original = parse_tmx_map_document(&original, &invented_path()).unwrap();
        let edited = parse_tmx_map_document(&edited, &invented_path()).unwrap();
        assert_eq!(original.tile_layers()[0].sort_base_y_at(0, 0), Some(96));
        let layer = &edited.tile_layers()[0];
        assert_eq!(layer.sort_base_y_at(0, 0), None);
        assert_eq!(layer.sort_base_y_at(1, 0), Some(64));
        assert_eq!(layer.sort_base_y_at(2, 0), None);
    }

    #[test]
    fn audits_every_shipped_tmx_external_tileset_reference() {
        let maps = scenario_package_dir().join("media/maps");
        let maps = Path::new(&maps);
        let scenario_root = maps
            .parent()
            .and_then(Path::parent)
            .expect("TMX directory should be nested below the scenario root");
        let mut files = fs::read_dir(maps)
            .expect("TMX map directory should be readable")
            .map(|entry| entry.expect("directory entry should be readable").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "tmx"))
            .collect::<Vec<_>>();
        files.sort();

        let mut parsed_documents = 0;
        let mut inline_tilesets = 0;
        let mut reference_count = 0;
        let mut distinct_sources = BTreeSet::new();
        for path in &files {
            let logical = path
                .strip_prefix(scenario_root)
                .expect("TMX should be inside scenario root")
                .to_str()
                .expect("pinned scenario paths should be UTF-8");
            let logical = ScenarioRelativePath::try_from(logical).unwrap();
            let xml = fs::read_to_string(path).expect("TMX file should be readable");
            let scan = scan_tmx_map_document(&xml, &logical)
                .unwrap_or_else(|error| panic!("{logical}: {error}"));
            inline_tilesets += scan.inline_tilesets;
            parsed_documents += usize::from(scan.inline_tilesets == 0);
            assert!(
                scan.document
                    .external_tilesets()
                    .windows(2)
                    .all(|pair| pair[0].first_gid() < pair[1].first_gid())
            );
            for reference in scan.document.external_tilesets() {
                assert_eq!(
                    Path::new(reference.source().as_str()).extension(),
                    Some(std::ffi::OsStr::new("tsx"))
                );
                assert!(
                    scenario_root.join(reference.source().as_str()).is_file(),
                    "{} has missing normalized target {}",
                    logical,
                    reference.source()
                );
                reference_count += 1;
                distinct_sources.insert(reference.source().clone());
            }
        }

        assert_eq!(files.len(), 93);
        assert_eq!(parsed_documents, 93);
        // Zero: every shipped map references its tilesets externally, so the parser's inline
        // branch has no production exercise; keep the count asserted so that reappearing is a decision rather than a surprise.
        assert_eq!(inline_tilesets, 0);
        // 322 and 16 until 2026-10-09, when the eight Astral Pixels tilesets were replaced by the
        // single project-authored `interior.tsx`; each map that listed several now lists one.
        // 207 since zone_01 gained a terrain-v7 ground layer on 2026-10-11.
        // Includes the Sunken Cave and Zone 08/09 expansions and Jep's Shaft.
        // 581 since 2026-12-06: the rebuilt Hearth Descent floor 4 lists three tilesets, not five.
        // 585 and 33 since the same day: Hearth Descent maps gained terrain-v7/terrain-v8 floors.
        // 584 and 32 since the same day: Final Stronghold's flattened terrain-backing seams became
        // terrain-v7 Rock_Black floor plus Rock_Dark edge tiles.
        // 585 since the same day: Final Stronghold props reuse wardens-vaults tiles.
        // 31 since the same day: terrain-v8 replaced terrain-v7 in every map.
        // 591 and 32 since 2026-12-07: six Hearth Descent maps use the shared stairs tileset.
        // 640 since 2026-12-12: 48 interior maps cast floor shadows from shadow.tsx.
        // The excavation and spiral previews are also present in the playable map directory.
        assert_eq!(reference_count, 655);
        assert_eq!(distinct_sources.len(), 33);
    }

    #[test]
    fn audits_every_shipped_csv_tile_layer() {
        let maps = scenario_package_dir().join("media/maps");
        let maps = Path::new(&maps);
        let scenario_root = maps
            .parent()
            .and_then(Path::parent)
            .expect("TMX directory should be nested below the scenario root");
        let mut files = fs::read_dir(maps)
            .expect("TMX map directory should be readable")
            .map(|entry| entry.expect("directory entry should be readable").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "tmx"))
            .collect::<Vec<_>>();
        files.sort();

        let mut layer_count = 0;
        let mut gid_count = 0;
        let mut flip_combination_counts = [0_usize; 8];
        for path in &files {
            let logical = path
                .strip_prefix(scenario_root)
                .expect("TMX should be inside scenario root")
                .to_str()
                .expect("pinned scenario paths should be UTF-8");
            let logical = ScenarioRelativePath::try_from(logical).unwrap();
            let xml = fs::read_to_string(path).expect("TMX file should be readable");
            let document = scan_tmx_map_document(&xml, &logical)
                .unwrap_or_else(|error| panic!("{logical}: {error}"))
                .document;
            for layer in document
                .tile_layers()
                .iter()
                .filter(|layer| layer.group_path() == ["Occlusion"])
            {
                assert_eq!(
                    layer.role(),
                    Some(TmxLayerRole::SortableArt),
                    "{logical}: occlusion layer {}",
                    layer.name()
                );
            }
            // A pattern walkthrough can contain only ground, collision, and sortable walls.
            if !logical.as_str().ends_with("/poc-pattern-11-spiral.tmx") {
                assert!(
                    document
                        .tile_layer_with_role(TmxLayerRole::Structures)
                        .or_else(|| document.tile_layer_with_role(TmxLayerRole::Features))
                        .is_some(),
                    "{logical}: missing an architecture or terrain layer"
                );
                assert!(
                    document
                        .tile_layer_with_role(TmxLayerRole::Objects)
                        .or_else(|| document.tile_layer_with_role(TmxLayerRole::SortableArt))
                        .is_some(),
                    "{logical}: missing an objects or sortable art layer"
                );
            }
            for role in [TmxLayerRole::Base, TmxLayerRole::Collision] {
                assert!(
                    document.tile_layer_with_role(role).is_some(),
                    "{logical}: missing {role:?}"
                );
            }
            let collision = document
                .tile_layer_with_role(TmxLayerRole::Collision)
                .unwrap();
            for chest in crate::scenario_item_box::item_box_placements(&document).unwrap() {
                assert!(
                    !collision
                        .gid_at(chest.position.x as u32, chest.position.y as u32)
                        .unwrap()
                        .is_empty(),
                    "{logical}: chest {} needs collision beneath its center",
                    chest.instance_id
                );
            }
            let mut roles = HashSet::new();
            for layer in document.tile_layers() {
                let role = layer
                    .role()
                    .unwrap_or_else(|| panic!("{logical}: unapproved layer {}", layer.name()));
                assert!(
                    role == TmxLayerRole::SortableArt || roles.insert(role),
                    "{logical}: duplicate layer {}",
                    layer.name()
                );
                if role.is_game_logic() {
                    assert!(
                        !layer.visible(),
                        "{logical}: {} is semantic data",
                        layer.name()
                    );
                }
                assert_eq!(layer.width(), document.header().width());
                assert_eq!(layer.height(), document.header().height());
                assert_eq!(
                    layer.gids().len(),
                    usize::try_from(layer.width() * layer.height()).unwrap()
                );
                layer_count += 1;
                gid_count += layer.gids().len();
                for gid in layer.gids() {
                    let combination = usize::from(gid.flip_horizontally())
                        | (usize::from(gid.flip_vertically()) << 1)
                        | (usize::from(gid.flip_diagonally()) << 2);
                    flip_combination_counts[combination] += 1;
                }
            }
        }

        assert_eq!(files.len(), 93);
        assert_eq!(layer_count, 831);
        assert_eq!(gid_count, 1217681);
        assert_eq!(
            flip_combination_counts,
            [1208545, 5681, 1213, 1126, 730, 199, 179, 8]
        );
    }

    #[test]
    fn audits_every_shipped_rectangle_object_group() {
        let maps = scenario_package_dir().join("media/maps");
        let maps = Path::new(&maps);
        let scenario_root = maps
            .parent()
            .and_then(Path::parent)
            .expect("TMX directory should be nested below the scenario root");
        let mut files = fs::read_dir(maps)
            .expect("TMX map directory should be readable")
            .map(|entry| entry.expect("directory entry should be readable").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "tmx"))
            .collect::<Vec<_>>();
        files.sort();

        let mut portal_groups = 0;
        let mut boss_groups = 0;
        let mut box_groups = 0;
        let mut objects = 0;
        let mut zero_sized_objects = 0;
        let mut properties = 0;
        let mut property_strings = 0;
        let mut property_integers = 0;
        let mut property_floats = 0;
        let mut property_booleans = 0;
        let mut runtime_portals = 0;
        for path in &files {
            let logical = path
                .strip_prefix(scenario_root)
                .expect("TMX should be inside scenario root")
                .to_str()
                .expect("pinned scenario paths should be UTF-8");
            let logical = ScenarioRelativePath::try_from(logical).unwrap();
            let xml = fs::read_to_string(path).expect("TMX file should be readable");
            let document = scan_tmx_map_document(&xml, &logical)
                .unwrap_or_else(|error| panic!("{logical}: {error}"))
                .document;
            for group in document.object_groups() {
                match group.name() {
                    "portals" => portal_groups += 1,
                    "boss_enemy" => boss_groups += 1,
                    "item_boxes" => box_groups += 1,
                    name => panic!("unexpected accepted object-group name {name}"),
                }
                for object in group.objects() {
                    objects += 1;
                    zero_sized_objects +=
                        usize::from(object.width() == 0.0 && object.height() == 0.0);
                    properties += object.properties().len();
                    if group.name() == "portals" && !object.properties().is_empty() {
                        runtime_portals += 1;
                    }
                    for property in object.properties() {
                        match property.value() {
                            TmxPropertyValue::String(_) => property_strings += 1,
                            TmxPropertyValue::Integer(_) => property_integers += 1,
                            TmxPropertyValue::Float(_) => property_floats += 1,
                            TmxPropertyValue::Boolean(_) => property_booleans += 1,
                        }
                    }
                }
            }
        }

        assert_eq!(files.len(), 93);
        assert_eq!(portal_groups, 91);
        assert_eq!(boss_groups, 12);
        assert_eq!(box_groups, 20);
        assert_eq!(objects, 265);
        assert_eq!(zero_sized_objects, 4);
        assert_eq!(runtime_portals, 184);
        assert_eq!(properties, 620);
        assert_eq!(property_strings, 252);
        assert_eq!(property_integers, 368);
        assert_eq!(property_floats, 0);
        assert_eq!(property_booleans, 0);
    }
}
