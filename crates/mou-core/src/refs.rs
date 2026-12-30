//! Keys of the body references: landmarks and reference lines (D20, T14).
//!
//! The references themselves live in the body asset (`mou_mesh::body`); the core only names
//! them in the protocol (snap targets, anchor points). The keys of `mou-mesh` have the same
//! names in the same order: [`LandmarkKey::to_mesh`] and [`RefLineKey::to_mesh`] convert by
//! index, and a test fails if the two lists diverge. The rings of the limbs, the last eight of
//! [`RefLineKey`], are the core's own: found on the body when it is loaded
//! ([`crate::scene::limbs`]), not in the asset.
//!
//! Both cross the bridge as camelCase strings (`"bustApexL"`). `L` and `R` are the body's
//! own left and right (D15: +X is the body's left).

use mou_mesh::body as mesh;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A named point on the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum LandmarkKey {
    TopOfHead,
    Sole,
    Crotch,
    BustApexL,
    BustApexR,
    NeckFront,
    NeckBack,
    NeckSideL,
    NeckSideR,
    ShoulderL,
    ShoulderR,
    UnderarmL,
    UnderarmR,
    ElbowL,
    ElbowR,
    WristL,
    WristR,
    WaistFront,
    WaistBack,
    WaistSideL,
    WaistSideR,
}

impl LandmarkKey {
    pub const COUNT: usize = 21;

    /// Every key, in declaration order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::TopOfHead,
        Self::Sole,
        Self::Crotch,
        Self::BustApexL,
        Self::BustApexR,
        Self::NeckFront,
        Self::NeckBack,
        Self::NeckSideL,
        Self::NeckSideR,
        Self::ShoulderL,
        Self::ShoulderR,
        Self::UnderarmL,
        Self::UnderarmR,
        Self::ElbowL,
        Self::ElbowR,
        Self::WristL,
        Self::WristR,
        Self::WaistFront,
        Self::WaistBack,
        Self::WaistSideL,
        Self::WaistSideR,
    ];

    /// Dense index in `0..COUNT`.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The same key in `mou-mesh`.
    pub const fn to_mesh(self) -> mesh::LandmarkKey {
        mesh::LandmarkKey::ALL[self.index()]
    }

    /// The same key in the core.
    pub const fn from_mesh(key: mesh::LandmarkKey) -> Self {
        Self::ALL[key.index()]
    }
}

const _: () = assert!(LandmarkKey::COUNT == mesh::LandmarkKey::COUNT);
const _: () = assert!(RefLineKey::IN_ASSET == mesh::RefLineKey::COUNT);

/// A named reference line on the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum RefLineKey {
    CenterFront,
    CenterBack,
    Bust,
    Underbust,
    Waist,
    Hips,
    SideL,
    SideR,
    ShoulderLineL,
    ShoulderLineR,
    NeckBase,
    ArmholeL,
    ArmholeR,
    // Round the arms and the legs, closed: where a sleeve or a trouser leg ends.
    ElbowL,
    ElbowR,
    WristL,
    WristR,
    KneeL,
    KneeR,
    AnkleL,
    AnkleR,
}

impl RefLineKey {
    pub const COUNT: usize = 21;

    /// The first of them are in the asset of the body.
    const IN_ASSET: usize = 13;

    /// Every key, in declaration order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::CenterFront,
        Self::CenterBack,
        Self::Bust,
        Self::Underbust,
        Self::Waist,
        Self::Hips,
        Self::SideL,
        Self::SideR,
        Self::ShoulderLineL,
        Self::ShoulderLineR,
        Self::NeckBase,
        Self::ArmholeL,
        Self::ArmholeR,
        Self::ElbowL,
        Self::ElbowR,
        Self::WristL,
        Self::WristR,
        Self::KneeL,
        Self::KneeR,
        Self::AnkleL,
        Self::AnkleR,
    ];

    /// Dense index in `0..COUNT`.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The rings of the limbs, not in the asset.
    pub const LIMBS: [Self; Self::COUNT - Self::IN_ASSET] = [
        Self::ElbowL,
        Self::ElbowR,
        Self::WristL,
        Self::WristR,
        Self::KneeL,
        Self::KneeR,
        Self::AnkleL,
        Self::AnkleR,
    ];

    /// The place of the key in [`Self::LIMBS`]; `None` for a line of the asset.
    pub const fn limb(self) -> Option<usize> {
        self.index().checked_sub(Self::IN_ASSET)
    }

    /// The same key in `mou-mesh`; `None` for a ring of a limb, which the asset does not have.
    pub const fn to_mesh(self) -> Option<mesh::RefLineKey> {
        if self.index() < Self::IN_ASSET {
            Some(mesh::RefLineKey::ALL[self.index()])
        } else {
            None
        }
    }

    /// Whether the line is a ring.
    pub const fn is_closed(self) -> bool {
        match self.to_mesh() {
            Some(key) => key.is_closed(),
            None => true,
        }
    }

    /// The same line on the body's left, for one of its right.
    pub const fn on_the_left(self) -> Option<Self> {
        match self {
            Self::SideR => Some(Self::SideL),
            Self::ShoulderLineR => Some(Self::ShoulderLineL),
            Self::ArmholeR => Some(Self::ArmholeL),
            Self::ElbowR => Some(Self::ElbowL),
            Self::WristR => Some(Self::WristL),
            Self::KneeR => Some(Self::KneeL),
            Self::AnkleR => Some(Self::AnkleL),
            _ => None,
        }
    }

    /// The same key in the core.
    pub const fn from_mesh(key: mesh::RefLineKey) -> Self {
        Self::ALL[key.index()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_keys() {
        assert_eq!(
            serde_json::to_string(&LandmarkKey::BustApexL).unwrap(),
            r#""bustApexL""#
        );
        assert_eq!(
            serde_json::to_string(&RefLineKey::ShoulderLineR).unwrap(),
            r#""shoulderLineR""#
        );
    }

    #[test]
    /// `ALL` has `COUNT` entries (its type) and no repeats, so it lists every variant once
    /// as long as `COUNT` matches the number of variants.
    fn all_lists_every_key_once() {
        let mut landmarks = LandmarkKey::ALL.to_vec();
        landmarks.sort();
        landmarks.dedup();
        assert_eq!(landmarks, LandmarkKey::ALL);
        let mut lines = RefLineKey::ALL.to_vec();
        lines.sort();
        lines.dedup();
        assert_eq!(lines, RefLineKey::ALL);
    }

    /// The conversion goes by index: it is right only while both lists name the same keys
    /// in the same order.
    #[test]
    fn keys_match_the_ones_of_mou_mesh() {
        for key in LandmarkKey::ALL {
            assert_eq!(format!("{key:?}"), format!("{:?}", key.to_mesh()));
            assert_eq!(LandmarkKey::from_mesh(key.to_mesh()), key);
        }
        let mut limbs = Vec::new();
        for key in RefLineKey::ALL {
            let Some(mesh) = key.to_mesh() else {
                assert_eq!(key.limb(), Some(limbs.len()));
                limbs.push(key);
                continue;
            };
            assert_eq!(format!("{key:?}"), format!("{mesh:?}"));
            assert_eq!(RefLineKey::from_mesh(mesh), key);
            assert_eq!(key.limb(), None);
        }
        assert_eq!(limbs, RefLineKey::LIMBS);
    }
}
