use crate::shipyard::{self, Lane};
use bevy::{
    asset::embedded_asset, core_pipeline::tonemapping::Tonemapping, prelude::*,
    render::render_resource::AsBindGroup, shader::ShaderRef,
};
use station::{Id, Kind, Sky, Station};

#[derive(Resource, Default)]
pub struct City(pub Station);

#[derive(Resource, Default)]
pub struct Preview {
    pub sky: Option<Sky>,
    pub placement: Option<Ghost>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Ghost {
    pub kind: Kind,
    pub position: Vec3,
    pub moving: Option<Id>,
    pub valid: bool,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Space {
    #[uniform(0)]
    mode: Vec4,
    #[texture(1)]
    #[sampler(2)]
    map: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    nebula: Handle<Image>,
}

impl Material for Space {
    fn fragment_shader() -> ShaderRef {
        "embedded://terran/sky.wgsl".into()
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Hull {
    #[uniform(0)]
    tint: Vec4,
    #[texture(1)]
    #[sampler(2)]
    ceramic: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    machinery: Handle<Image>,
}
impl Material for Hull {
    fn fragment_shader() -> ShaderRef {
        "embedded://terran/hull.wgsl".into()
    }
}

#[derive(Resource)]
struct Fleet {
    models: [Handle<Mesh>; 4],
    shuttle: Handle<Mesh>,
    habitat: Handle<Mesh>,
    spare: Handle<Mesh>,
    paint: Handle<Hull>,
    valid: Handle<Hull>,
    invalid: Handle<Hull>,
    space: Handle<Space>,
}
#[derive(Component)]
struct SpaceDome;
#[derive(Component)]
struct Structure(Id);
#[derive(Component)]
struct Rotating;
#[derive(Component)]
struct Built;
#[derive(Component)]
struct Blueprint;

pub struct ScenePlugin;
impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "sky.wgsl");
        embedded_asset!(app, "assets/nebula.jpg");
        embedded_asset!(app, "hull.wgsl");
        embedded_asset!(app, "assets/ceramic.jpg");
        embedded_asset!(app, "assets/machinery.jpg");
        app.insert_resource(bevy::light::DirectionalLightShadowMap { size: 2048 });
        embedded_asset!(app, "assets/2k_earth_daymap.jpg");
        app.init_resource::<City>()
            .init_resource::<Preview>()
            .add_plugins((
                MaterialPlugin::<Space>::default(),
                MaterialPlugin::<Hull>::default(),
            ))
            .add_systems(Startup, setup)
            .add_systems(Update, (build, preview).chain())
            .add_systems(PostUpdate, animate.before(TransformSystems::Propagate));
    }
}

fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut paints: ResMut<Assets<Hull>>,
    mut skies: ResMut<Assets<Space>>,
) {
    let space = skies.add(Space {
        mode: Vec4::ZERO,
        map: server.load("embedded://terran/assets/2k_earth_daymap.jpg"),
        nebula: server.load("embedded://terran/assets/nebula.jpg"),
    });
    let dome = Sphere::new(540.)
        .mesh()
        .uv(32, 16)
        .with_inverted_winding()
        .unwrap();
    commands.spawn((
        SpaceDome,
        bevy::light::NotShadowCaster,
        Mesh3d(meshes.add(dome)),
        MeshMaterial3d(space.clone()),
    ));
    let mut camera = commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 0.77,
            near: 0.04,
            far: 900.,
            ..default()
        }),
        Transform::from_xyz(0., 11.6, 27.5).looking_at(Vec3::Y * 1.6, Vec3::Y),
        Msaa::Sample4,
        Tonemapping::None,
    ));
    #[cfg(not(feature = "webgl"))]
    camera.insert((
        bevy::render::view::Hdr,
        Tonemapping::SomewhatBoringDisplayTransform,
        bevy::post_process::bloom::Bloom {
            intensity: 0.135,
            low_frequency_boost: 0.38,
            ..bevy::post_process::bloom::Bloom::NATURAL
        },
    ));
    #[cfg(feature = "webgl")]
    camera.insert(Msaa::Off);
    commands.spawn((
        DirectionalLight {
            shadows_enabled: true,
            shadow_depth_bias: 0.002,
            shadow_normal_bias: 1.1,
            ..default()
        },
        Transform::from_xyz(0.72, 0.45, -0.66).looking_at(Vec3::ZERO, Vec3::Y),
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: if cfg!(feature = "webgl") { 1 } else { 2 },
            first_cascade_far_bound: 17.,
            maximum_distance: 54.,
            ..default()
        }
        .build(),
    ));
    let ceramic = server.load("embedded://terran/assets/ceramic.jpg");
    let machinery = server.load("embedded://terran/assets/machinery.jpg");
    let surface = |tint| Hull {
        tint,
        ceramic: ceramic.clone(),
        machinery: machinery.clone(),
    };
    let paint = paints.add(surface(Vec4::ZERO));
    commands.spawn((
        Mesh3d(meshes.add(shipyard::backbone())),
        MeshMaterial3d(paint.clone()),
    ));
    commands.insert_resource(Fleet {
        models: Kind::ALL.map(|kind| meshes.add(shipyard::structure(kind))),
        shuttle: meshes.add(shipyard::shuttle()),
        habitat: meshes.add(shipyard::habitat()),
        paint,
        spare: meshes.add(shipyard::spare()),
        valid: paints.add(surface(Vec4::new(0.04, 1.1, 1.8, 0.76))),
        invalid: paints.add(surface(Vec4::new(2., 0.11, 0.06, 0.84))),
        space,
    });
}

fn build(
    mut commands: Commands,
    city: Res<City>,
    fleet: Res<Fleet>,
    mut meshes: ResMut<Assets<Mesh>>,
    old: Query<Entity, With<Built>>,
) {
    if !city.is_changed() {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let s = &city.0;
    let paint = MeshMaterial3d(fleet.paint.clone());
    for (i, p) in station::PORTS[..12].iter().enumerate() {
        if !s.structures.iter().any(|node| node.position == *p) {
            commands.spawn((
                Built,
                Mesh3d(fleet.spare.clone()),
                paint.clone(),
                Transform::from_translation((*p).into())
                    .with_rotation(Quat::from_rotation_y(i as f32 * std::f32::consts::PI / 6.)),
            ));
        }
    }
    for node in &s.structures {
        let mut base = commands.spawn((
            Built,
            Structure(node.id),
            Mesh3d(fleet.models[node.kind as usize].clone()),
            paint.clone(),
            Transform::from_translation(node.position.into())
                .with_rotation(port_rotation(node.position)),
        ));
        if node.kind == Kind::Backend {
            base.with_child((
                Rotating,
                Mesh3d(fleet.habitat.clone()),
                paint.clone(),
                Transform::from_xyz(0., 0.54, 0.),
            ));
        }
    }
    for l in &s.links {
        let (Some(a), Some(b)) = (s.get(l.from), s.get(l.to)) else {
            continue;
        };
        let lane = Lane(a.position.into(), b.position.into());
        commands.spawn((Built, Mesh3d(meshes.add(lane.mesh())), paint.clone()));
        commands.spawn((Built, lane, Mesh3d(fleet.shuttle.clone()), paint.clone()));
    }
}

fn preview(
    mut commands: Commands,
    city: Res<City>,
    draft: Res<Preview>,
    fleet: Res<Fleet>,
    mut skies: ResMut<Assets<Space>>,
    mut built: Query<(&Structure, &mut Visibility)>,
    ghosts: Query<Entity, With<Blueprint>>,
) {
    if !draft.is_changed() && !city.is_changed() {
        return;
    }
    if let Some(space) = skies.get_mut(&fleet.space) {
        space.mode.x = draft.sky.unwrap_or(city.0.sky) as u32 as f32;
    }
    for entity in &ghosts {
        commands.entity(entity).despawn();
    }
    for (s, mut visible) in &mut built {
        *visible = if draft.placement.and_then(|g| g.moving) == Some(s.0) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    if let Some(ghost) = draft.placement {
        let color = if ghost.valid {
            &fleet.valid
        } else {
            &fleet.invalid
        };
        commands.spawn((
            Blueprint,
            Mesh3d(fleet.models[ghost.kind as usize].clone()),
            MeshMaterial3d(color.clone()),
            Transform::from_translation(ghost.position)
                .with_rotation(port_rotation(ghost.position.into())),
        ));
    }
}

fn animate(
    time: Res<Time>,
    camera: Single<&Transform, With<Camera3d>>,
    mut objects: Query<
        (&mut Transform, Has<SpaceDome>, Has<Rotating>, Option<&Lane>),
        Without<Camera3d>,
    >,
) {
    let t = time.elapsed_secs();
    for (mut pose, dome, ring, route) in &mut objects {
        if dome {
            pose.translation = camera.translation
        }
        if ring {
            pose.rotation = Quat::from_rotation_y(t * 0.31)
        }
        if let Some(lane) = route {
            let u = (t * 1.9 / lane.0.distance(lane.1) + lane.0.x * 0.125).rem_euclid(1.);
            pose.translation = lane.at(u) + Vec3::Y * 0.22;
            pose.look_to(lane.at(u + 0.001) - lane.at(u), Vec3::Y);
        }
    }
}

fn port_rotation(p: station::Point) -> Quat {
    Quat::from_rotation_y(station::port(p).unwrap_or(0) as f32 * std::f32::consts::PI / 6.)
}
