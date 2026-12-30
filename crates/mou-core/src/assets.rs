//! Assets built into the binary.
//!
//! The base body is embedded with `include_bytes!`: the web app has no file to fetch and the
//! desktop app no path to resolve. It weighs about 0.5 MB gzip in the WASM bundle.

use mou_mesh::body::BODY_FEMALE_V1;

/// The `.moubody` bytes of the base body `id`, or `None` for an unknown id. Decode them with
/// [`BodyAsset::decode`](mou_mesh::body::BodyAsset::decode), which validates everything.
pub fn base_body(id: u32) -> Option<&'static [u8]> {
    match id {
        BODY_FEMALE_V1 => Some(include_bytes!("../../../assets/body/female-v1.moubody")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use mou_mesh::body::BodyAsset;

    use super::*;

    #[test]
    fn the_female_body_decodes_and_names_itself() {
        let bytes = base_body(BODY_FEMALE_V1).expect("built in");
        let asset = BodyAsset::decode(bytes).expect("valid asset");
        assert_eq!(asset.meta.body_id, BODY_FEMALE_V1);
        assert!(base_body(BODY_FEMALE_V1 + 1).is_none());
    }
}
