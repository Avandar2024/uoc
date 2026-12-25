use super::*;
struct TestSource {
    calls: std::cell::Cell<usize>,
    result: Result<Option<&'static str>, &'static str>,
}

impl TestSource {
    fn new(result: Result<Option<&'static str>, &'static str>) -> Self {
        Self {
            calls: default(),
            result,
        }
    }
}

impl FigureSource for TestSource {
    fn load(&self, _: &str) -> Result<Option<crate::art::FigureAsset>, Error> {
        self.calls.set(self.calls.get() + 1);
        Ok(self
            .result
            .map_err(Error::Format)?
            .map(|name| crate::art::FigureAsset {
                name: name.into(),
                mesh: Cuboid::default().into(),
                material: default(),
                diffuse: None,
                normal_specular: None,
                poses: vec![Transform::IDENTITY],
            }))
    }
}

#[test]
fn ordered_sources_decode_each_type_once_and_share_handles() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>();
    let first = TestSource::new(Ok(None));
    let second = TestSource::new(Ok(Some("model")));
    let unused = TestSource::new(Err("unexpected source"));
    let tags = BTreeMap::from([
        (UnitId(1), "same".to_string()),
        (UnitId(2), "same".to_string()),
    ]);
    let names = install(&mut app, FactionId(1), &tags, &[&first, &second, &unused]).unwrap();
    assert_eq!(
        (first.calls.get(), second.calls.get(), unused.calls.get()),
        (1, 1, 0)
    );
    assert_eq!(app.world().resource::<Figures>().catalog.len(), 1);
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 1);
    assert_eq!(names.len(), 2);
}

#[test]
fn corrupt_source_does_not_silently_substitute_art() {
    let failed = TestSource::new(Err("bad metadata"));
    let unused = TestSource::new(Ok(Some("wrong")));
    let tags = BTreeMap::from([(UnitId(1), "unit".to_string())]);
    let result = install(&mut App::new(), FactionId(1), &tags, &[&failed, &unused]);
    assert!(matches!(result, Err(Error::Format("bad metadata"))));
    assert_eq!(unused.calls.get(), 0);
}
