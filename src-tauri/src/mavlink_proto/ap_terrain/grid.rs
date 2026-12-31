// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot terrain grid geometry (AP_Terrain TerrainUtil.cpp, Location.cpp, 4.6.3): blocks of 28 x 32 points
// counted from the whole-degree corner. Dev-Docs active/ARDUPILOT_TERRAIN_SUPPLY.md.

/// ArduPilot's `LOCATION_SCALING_FACTOR` (m per degE7 of latitude) and its inverse.
pub const LATLON_TO_M: f64 = 0.011131884502145034;
pub const LATLON_TO_M_INV: f64 = 89.83204953368922;

/// Points of a block north / east; a block starts every 24 / 28 points (one sub-grid of overlap).
pub const BLOCK_SIZE_X: u32 = 28;
pub const BLOCK_SIZE_Y: u32 = 32;
pub const BLOCK_SPACING_X: u32 = 24;
pub const BLOCK_SPACING_Y: u32 = 28;
/// 7 x 8 sub-grids of 4 x 4 points; mask bit = 8 * row_north + col_east.
pub const SUBGRID: u32 = 4;
pub const SUBGRIDS_Y: u32 = 8;
pub const ALL_BITS: u64 = (1 << 56) - 1;
/// The firmware matches a block corner to this many degE7 (`TERRAIN_LATLON_EQUAL`).
pub const MARGIN_E7: i64 = 5;

const DEG_E7: i64 = 10_000_000;

/// `floor` of a degE7 value in whole degrees, the firmware's way (`(v - 9999999) / 1e7` below zero).
pub fn floor_deg(v: i32) -> i32 {
    let v = v as i64;
    ((if v < 0 { v - (DEG_E7 - 1) } else { v }) / DEG_E7) as i32
}

/// `Location::longitude_scale`: cos of the latitude, never below 0.01.
pub fn longitude_scale(lat_e7: i64) -> f64 {
    (lat_e7 as f64 * 1.0e-7).to_radians().cos().max(0.01)
}

/// `Location::diff_longitude(lon1, lon2)`: lon1 - lon2 across the antimeridian.
pub fn diff_longitude(lon1: i32, lon2: i32) -> i64 {
    let mut d = lon1 as i64 - lon2 as i64;
    if d > 1_800_000_000 {
        d -= 3_600_000_000;
    } else if d < -1_800_000_000 {
        d += 3_600_000_000;
    }
    d
}

fn wrap_longitude(lon: i64) -> i32 {
    let lon = if lon > 1_800_000_000 {
        lon - 3_600_000_000
    } else if lon < -1_800_000_000 {
        lon + 3_600_000_000
    } else {
        lon
    };
    lon as i32
}

fn limit_latitude(lat: i64) -> i32 {
    let lat = if lat > 900_000_000 {
        1_800_000_000 - lat
    } else if lat < -900_000_000 {
        -(1_800_000_000 + lat)
    } else {
        lat
    };
    lat as i32
}

/// `Location::offset_latlng`: integer degE7 truncation and the longitude scale at the mid latitude, as on the FC.
pub fn offset_latlng(lat: i32, lon: i32, north_m: f64, east_m: f64) -> (i32, i32) {
    let dlat = (north_m * LATLON_TO_M_INV) as i32;
    let dlng = ((east_m * LATLON_TO_M_INV) / longitude_scale(lat as i64 + (dlat / 2) as i64)) as i64;
    (limit_latitude(lat as i64 + dlat as i64), wrap_longitude(dlng + lon as i64))
}

/// One terrain block of the FC: degree corner, block indices, grid spacing (m).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Block {
    pub lat_deg: i32,
    pub lon_deg: i32,
    pub gx: u32,
    pub gy: u32,
    pub spacing: u16,
}

impl Block {
    /// `calculate_grid_info`: the block the FC files a location under.
    pub fn containing(lat: i32, lon: i32, spacing: u16) -> Block {
        let lat_deg = floor_deg(lat);
        let lon_deg = floor_deg(lon);
        let (ref_lat, ref_lon) = (lat_deg as i64 * DEG_E7, lon_deg as i64 * DEG_E7);
        let s = spacing.max(1) as f64;
        let north = (lat as i64 - ref_lat) as f64 * LATLON_TO_M;
        let east = diff_longitude(lon, ref_lon as i32) as f64 * LATLON_TO_M * longitude_scale((lat as i64 + ref_lat) / 2);
        let idx_x = (north / s).max(0.0) as u32;
        let idx_y = (east / s).max(0.0) as u32;
        Block { lat_deg, lon_deg, gx: idx_x / BLOCK_SPACING_X, gy: idx_y / BLOCK_SPACING_Y, spacing }
    }

    /// The SW corner as the FC puts it into TERRAIN_REQUEST.
    pub fn corner(&self) -> (i32, i32) {
        // f32 products like the firmware's `grid_idx * SPACING * (float)grid_spacing`, exact in this range.
        let north = (self.gx * BLOCK_SPACING_X) as f32 * self.spacing as f32;
        let east = (self.gy * BLOCK_SPACING_Y) as f32 * self.spacing as f32;
        offset_latlng((self.lat_deg as i64 * DEG_E7) as i32, (self.lon_deg as i64 * DEG_E7) as i32, north as f64, east as f64)
    }

    /// The block whose corner a request names, or None for a corner no block of `spacing` has.
    pub fn from_corner(lat: i32, lon: i32, spacing: u16) -> Option<Block> {
        if spacing == 0 {
            return None;
        }
        let s = spacing as f64;
        // A corner sits inside its degree; the neighbouring degrees are tried for a corner a rounding step off it.
        let f = floor_deg(lat);
        for lat_deg in [f, f - 1, f + 1] {
            for lon_step in [0, -1, 1] {
                let lon_deg = wrap_deg(floor_deg(lon) + lon_step);
                let lat0 = lat_deg as i64 * DEG_E7;
                let lon0 = (lon_deg as i64 * DEG_E7) as i32;
                // A first-block corner a few degE7 short of its degree line still belongs to that degree.
                let dlat = lat as i64 - lat0;
                let dlon = diff_longitude(lon, lon0);
                if dlat < -MARGIN_E7 || dlon < -MARGIN_E7 {
                    continue;
                }
                let (dlat, dlon) = (dlat.max(0), dlon.max(0));
                let gx = (dlat as f64 * LATLON_TO_M / (BLOCK_SPACING_X as f64 * s)).round() as u32;
                let east = dlon as f64 * LATLON_TO_M * longitude_scale(lat0 + dlat / 2);
                let gy = (east / (BLOCK_SPACING_Y as f64 * s)).round() as u32;
                let b = Block { lat_deg, lon_deg, gx, gy, spacing };
                if b.matches_corner(lat, lon, spacing) {
                    return Some(b);
                }
            }
        }
        None
    }

    /// The FC's test for "same block": corner within `MARGIN_E7`, same spacing.
    pub fn matches_corner(&self, lat: i32, lon: i32, spacing: u16) -> bool {
        let (clat, clon) = self.corner();
        spacing == self.spacing && (clat as i64 - lat as i64).abs() <= MARGIN_E7 && diff_longitude(clon, lon).abs() <= MARGIN_E7
    }

    /// Point (`i` north, `j` east, fractional allowed) of this block, degrees, by the one-step formula: global indices
    /// from the degree corner, the longitude scale at the mean of the degree corner and the point.
    pub fn point(&self, i: f64, j: f64) -> (f64, f64) {
        let s = self.spacing as f64;
        let lat0 = self.lat_deg as f64 * 1.0e7;
        let lon0 = self.lon_deg as f64 * 1.0e7;
        let dlat = (BLOCK_SPACING_X as f64 * self.gx as f64 + i) * s * LATLON_TO_M_INV;
        let scale = ((lat0 + dlat / 2.0) * 1.0e-7).to_radians().cos().max(0.01);
        let dlon = (BLOCK_SPACING_Y as f64 * self.gy as f64 + j) * s * LATLON_TO_M_INV / scale;
        let mut lon = lon0 + dlon;
        if lon > 1.8e9 {
            lon -= 3.6e9;
        } else if lon < -1.8e9 {
            lon += 3.6e9;
        }
        ((lat0 + dlat) * 1.0e-7, lon * 1.0e-7)
    }

    /// A point well inside the block for TERRAIN_CHECK (degE7): the FC files it under this block.
    pub fn check_point(&self) -> (i32, i32) {
        let (lat, lon) = self.point(BLOCK_SIZE_X as f64 / 2.0 - 1.5, BLOCK_SIZE_Y as f64 / 2.0 - 1.5);
        ((lat * 1.0e7).round() as i32, (lon * 1.0e7).round() as i32)
    }
}

fn wrap_deg(d: i32) -> i32 {
    if d < -180 {
        d + 360
    } else if d >= 180 {
        d - 360
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e7(deg: f64) -> i32 {
        (deg * 1.0e7).round() as i32
    }

    /// Places: Alps, southern hemisphere west, the equator / prime meridian, near the antimeridian.
    const PLACES: [(f64, f64); 6] = [
        (47.42, 10.98),
        (-33.91, -70.12),
        (0.003, 0.004),
        (-0.4, -0.6),
        (64.1, -21.9),
        (-16.5, 179.95),
    ];

    #[test]
    fn floor_deg_below_zero() {
        assert_eq!(floor_deg(0), 0);
        assert_eq!(floor_deg(9_999_999), 0);
        assert_eq!(floor_deg(10_000_000), 1);
        assert_eq!(floor_deg(-1), -1);
        assert_eq!(floor_deg(-10_000_000), -1);
        assert_eq!(floor_deg(-10_000_001), -2);
        assert_eq!(floor_deg(-1_800_000_000), -180);
    }

    #[test]
    fn corner_maps_back_to_its_block() {
        for spacing in [30u16, 100] {
            for (lat, lon) in PLACES {
                let b = Block::containing(e7(lat), e7(lon), spacing);
                let (clat, clon) = b.corner();
                assert_eq!(Block::from_corner(clat, clon, spacing), Some(b), "{lat},{lon} s{spacing}");
                // A corner a few degE7 off (another generator's rounding) is still the same block.
                assert_eq!(Block::from_corner(clat + 4, clon - 4, spacing), Some(b));
            }
        }
    }

    #[test]
    fn corner_is_the_blocks_first_point() {
        for spacing in [30u16, 100] {
            for (lat, lon) in PLACES {
                let b = Block::containing(e7(lat), e7(lon), spacing);
                let (clat, clon) = b.corner();
                let (plat, plon) = b.point(0.0, 0.0);
                assert!((e7(plat) as i64 - clat as i64).abs() <= MARGIN_E7, "{lat},{lon}");
                assert!(diff_longitude(e7(plon), clon).abs() <= MARGIN_E7, "{lat},{lon}");
            }
        }
    }

    #[test]
    fn a_point_maps_back_to_its_index() {
        for spacing in [30u16, 100] {
            for (lat, lon) in PLACES {
                let b = Block::containing(e7(lat), e7(lon), spacing);
                // Inside the non-overlapping part (i < 24, j < 28) a point is filed under this block, a half
                // step off the grid line so truncation cannot tip it over.
                for (i, j) in [(0.5, 0.5), (12.5, 14.5), (23.5, 27.5), (3.5, 20.5)] {
                    let (plat, plon) = b.point(i, j);
                    assert_eq!(Block::containing(e7(plat), e7(plon), spacing), b, "{lat},{lon} s{spacing} ({i},{j})");
                }
                // The overlap row / column belong to the next block north / east.
                let (plat, plon) = b.point(24.5, 0.5);
                assert_eq!(Block::containing(e7(plat), e7(plon), spacing).gx, b.gx + 1);
                let (clat, clon) = b.check_point();
                assert_eq!(Block::containing(clat, clon, spacing), b);
            }
        }
    }

    #[test]
    fn block_at_a_degrees_east_edge_reaches_into_the_next_degree() {
        for spacing in [30u16, 100] {
            let b = Block::containing(e7(47.5), e7(11.9999), spacing);
            assert_eq!((b.lat_deg, b.lon_deg), (47, 11));
            let (_, clon) = b.corner();
            assert!(clon < e7(12.0), "the corner stays in its degree");
            let (_, far) = b.point(0.0, (BLOCK_SIZE_Y - 1) as f64);
            assert!(far > 12.0, "its last column lies in the next degree ({far})");
            assert_eq!(Block::from_corner(b.corner().0, clon, spacing), Some(b));
        }
        // Near the antimeridian the longitude wraps.
        let b = Block::containing(e7(-16.5), e7(179.9999), 100);
        let (_, far) = b.point(0.0, (BLOCK_SIZE_Y - 1) as f64);
        assert!(far < -179.0, "wrapped ({far})");
    }

    /// The firmware with `ftype` = float: f32 products and scale. The f64 corner must match it within the margin.
    fn corner_f32(b: &Block) -> (i32, i32) {
        let north = (b.gx * BLOCK_SPACING_X) as f32 * b.spacing as f32;
        let east = (b.gy * BLOCK_SPACING_Y) as f32 * b.spacing as f32;
        let lat = b.lat_deg * 10_000_000;
        let lon = b.lon_deg * 10_000_000;
        let dlat = (north as f64 * LATLON_TO_M_INV) as i32;
        let scale = ((lat + dlat / 2) as f32 * (1.0e-7_f32 * std::f32::consts::PI / 180.0)).cos().max(0.01);
        let dlng = ((east as f64 * LATLON_TO_M_INV) / scale as f64) as i64;
        (lat + dlat, wrap_longitude(dlng + lon as i64))
    }

    #[test]
    fn corner_matches_a_float_firmware_within_the_margin() {
        for spacing in [30u16, 100] {
            for (lat, lon) in PLACES {
                for dlat in [0.0, 0.31, 0.77, 0.99] {
                    for dlon in [0.0, 0.42, 0.98] {
                        let b = Block::containing(e7(lat.floor() + dlat), e7(lon.floor() + dlon), spacing);
                        let (a, f) = (b.corner(), corner_f32(&b));
                        assert!((a.0 as i64 - f.0 as i64).abs() <= MARGIN_E7, "{b:?}");
                        assert!(diff_longitude(a.1, f.1).abs() <= MARGIN_E7, "{b:?}");
                        assert!(b.matches_corner(f.0, f.1, spacing));
                    }
                }
            }
        }
    }

    #[test]
    fn offset_mirrors_the_firmware_rounding() {
        // 1000 m north is 89832.04 degE7, truncated.
        assert_eq!(offset_latlng(0, 0, 1000.0, 0.0), (89_832, 0));
        assert_eq!(offset_latlng(0, 0, -1000.0, 0.0), (-89_832, 0));
        // East at 60 N: twice the degE7 of the equator.
        let (_, lon) = offset_latlng(600_000_000, 0, 0.0, 1000.0);
        assert!((lon - 179_664).abs() <= 2, "{lon}");
    }
}
