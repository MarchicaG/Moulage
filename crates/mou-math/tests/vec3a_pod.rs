//! Compile-time check that `glam::Vec3A` can be uploaded to the GPU without copies.

#[test]
fn vec3a_is_pod_and_16_bytes() {
    fn assert_pod<T: bytemuck::Pod>() {}
    assert_pod::<glam::Vec3A>();
    assert_eq!(std::mem::size_of::<glam::Vec3A>(), 16);
    let v = [glam::Vec3A::new(1.0, 2.0, 3.0)];
    let bytes: &[u8] = bytemuck::cast_slice(&v);
    assert_eq!(bytes.len(), 16);
}
