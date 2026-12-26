use crate::shipyard::{self, Dock, Lane, Route};
use bevy::{
    asset::embedded_asset, core_pipeline::tonemapping::Tonemapping, prelude::*,
    render::render_resource::AsBindGroup, shader::ShaderRef,
};
use bevy_picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility};
use station::{Equipment, Id, Kind, Link, Module, Relation, Sky, Station};

#[derive(Resource, Default)]
pub struct City(pub Station);

#[derive(Resource, Default, PartialEq)]
pub struct Preview {
    pub sky: Option<Sky>,
    pub placement: Option<Ghost>,
    pub workshop: Option<Workshop>,
    pub diagram: Option<Diagram>,
    /// Left edge of usable diagram space in logical HUD units.
    pub diagram_left: f32,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Diagram {
    Project,
    Service(Id),
    Route(Link),
}

impl Diagram {
    pub fn contains(self, id: Id) -> bool {
        match self {
            Self::Project => true,
            Self::Service(n) => n == id,
            Self::Route(l) => l.from == id || l.to == id,
        }
    }
}

#[derive(PartialEq)]
pub struct Workshop {
    pub owner: Id,
    pub modules: Vec<Module>,
    pub selected: Option<usize>,
}

impl Workshop {
    fn wheel_rotation(&self) -> Option<Quat> {
        let socket = shipyard::ring_socket(self.modules.len(), self.selected?);
        Some(Quat::from_rotation_y(0.38) * socket.rotation.inverse())
    }

    /// Fixed point at the center of the selected equipment after the wheel settles.
    pub fn focus(&self, kind: Kind) -> Option<Vec3> {
        let i = self.selected?;
        let n = self.modules.len();
        let center = |mount: Transform| mount.transform_point(Vec3::Y * 0.6);
        Some(match kind {
            Kind::Backend => {
                Quat::from_rotation_x(station::RING_TILT)
                    * self.wheel_rotation()?
                    * center(shipyard::ring_socket(n, i))
            }
            Kind::Frontend => center(shipyard::wing_socket(n, i)),
            Kind::Database => center(shipyard::vault_socket(n, i)),
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Ghost {
    pub kind: Kind,
    pub position: Vec3,
    pub moving: Option<Id>,
    pub anchor: Option<Id>,
    pub attachment: Option<station::Attachment>,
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
    #[texture(5)]
    #[sampler(6)]
    weather: Handle<Image>,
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
}
impl Material for Hull {
    fn fragment_shader() -> ShaderRef {
        "embedded://terran/hull.wgsl".into()
    }
}

#[derive(Resource)]
struct Fleet {
    models: std::collections::HashMap<(usize, usize), Handle<Mesh>>,
    shuttle: Handle<Mesh>,
    joint: Handle<Mesh>,
    mast: Handle<Mesh>,
    wings: [Handle<Mesh>; 2],
    vault_wing: Handle<Mesh>,
    inspection: [Handle<Mesh>; 2],
    fittings: [Handle<Mesh>; 3],
    spans: [Handle<Mesh>; 4],
    rings: std::collections::HashMap<usize, Handle<Mesh>>,
    paint: Handle<Hull>,
    valid: Handle<Hull>,
    invalid: Handle<Hull>,
    space: Handle<Space>,
}
#[derive(Component)]
enum Motion {
    SpaceDome,
    Sun,
    Habitat,
    Fitting(Drive),
    Transit(shipyard::ShuttleRun),
    Inspect(shipyard::InspectionRail, bool),
}
struct Drive {
    gear: Equipment,
    base: Quat,
    on_ring: bool,
    phase: f32,
}

impl Drive {
    fn pivot(&self, pose: Transform) -> Vec3 {
        if self.gear == Equipment::Radiator {
            pose.translation
        } else {
            pose.transform_point(Vec3::Y * shipyard::PIVOT)
        }
    }

    fn point(&self, ring: Quat, sun: Quat, t: f32) -> Quat {
        let local = if self.on_ring {
            ring.inverse() * sun
        } else {
            sun
        };
        match self.gear {
            Equipment::Solar => local,
            Equipment::Radiator => {
                // Rotate about the fluid union. A panel in the local XY
                // plane rejects heat broadside while presenting its edge to the Sun.
                let light = self.base.inverse() * local * Vec3::Z;
                self.base * Quat::from_rotation_y((-light.z).atan2(light.x))
            }
            Equipment::Dish => {
                let azimuth = 0.74 * (t * 0.29 + self.phase).sin();
                let altitude = 0.56 + 0.18 * (t * 0.23 + self.phase).cos();
                self.base * Quat::from_rotation_y(azimuth) * Quat::from_rotation_x(altitude)
            }
        }
    }
}

#[derive(Component)]
enum Built {
    Structure(Id),
    Span(Link),
}
#[derive(Component)]
struct Blueprint;

#[derive(Component, Clone, Copy)]
pub struct Socket(pub usize, pub Option<Id>);

impl Fleet {
    fn assemble(
        &mut self,
        meshes: &mut Assets<Mesh>,
        base: &mut EntityCommands,
        kind: Kind,
        modules: &[Module],
        paint: MeshMaterial3d<Hull>,
        owner: Option<Id>,
    ) {
        let count = modules.len();
        let hull = self
            .models
            .entry((kind as usize, count))
            .or_insert_with(|| meshes.add(shipyard::structure(kind, count)));
        base.insert((Mesh3d(hull.clone()), paint.clone()));
        match kind {
            Kind::Backend => {
                let rail = self
                    .rings
                    .entry(count)
                    .or_insert_with(|| meshes.add(shipyard::habitat(count)));
                let rail = Mesh3d(rail.clone());
                base.insert(Motion::Habitat);
                base.with_children(|parent| {
                    let mut frame = parent.spawn((
                        Transform::from_rotation(Quat::from_rotation_x(station::RING_TILT)),
                        rail,
                        paint.clone(),
                    ));
                    for pose in shipyard::power_ports(count) {
                        let drive = Drive {
                            gear: Equipment::Solar,
                            base: pose.rotation,
                            on_ring: true,
                            phase: 0.,
                        };
                        self.install(&mut frame, &paint, pose, drive, None);
                    }
                    self.equip(&mut frame, modules, &paint, kind, owner);
                });
            }
            Kind::Frontend | Kind::Database => {
                let (wing, axis) = if kind == Kind::Frontend {
                    (
                        &self.wings[usize::from(count > 0)],
                        shipyard::power_axis as fn(usize, f32) -> Vec3,
                    )
                } else {
                    (
                        &self.vault_wing,
                        shipyard::vault_axis as fn(usize, f32) -> Vec3,
                    )
                };
                for side in [-1., 1.] {
                    base.with_child((
                        Motion::Sun,
                        Mesh3d(wing.clone()),
                        paint.clone(),
                        Transform::from_translation(axis(count, side)),
                    ));
                }
                if kind == Kind::Database {
                    for rail in shipyard::inspection_rails(count) {
                        for (i, segment) in self.inspection.iter().enumerate() {
                            base.with_child((
                                Motion::Inspect(rail, i == 1),
                                Mesh3d(segment.clone()),
                                paint.clone(),
                            ));
                        }
                    }
                }
                self.equip(base, modules, &paint, kind, owner);
            }
        }
    }

    fn equip(
        &self,
        frame: &mut EntityCommands,
        modules: &[Module],
        paint: &MeshMaterial3d<Hull>,
        kind: Kind,
        owner: Option<Id>,
    ) {
        let socket = match kind {
            Kind::Backend => shipyard::ring_socket,
            Kind::Frontend => shipyard::wing_socket,
            Kind::Database => shipyard::vault_socket,
        };
        for (i, module) in modules.iter().enumerate() {
            let pose = socket(modules.len(), i);
            let gear = module.equipment;
            let drive = Drive {
                gear,
                base: pose.rotation,
                on_ring: kind == Kind::Backend,
                phase: i as f32 * 2.36,
            };
            self.install(frame, paint, pose, drive, Some(Socket(i, owner)));
        }
    }

    fn install(
        &self,
        frame: &mut EntityCommands,
        paint: &MeshMaterial3d<Hull>,
        pose: Transform,
        drive: Drive,
        index: Option<Socket>,
    ) {
        let gear = drive.gear;
        frame.with_children(|frame| {
            if gear != Equipment::Radiator {
                let mut mast = frame.spawn((Mesh3d(self.mast.clone()), paint.clone(), pose));
                if let Some(i) = index {
                    mast.insert(i);
                }
            }
            let gear_pose = Transform::from_translation(drive.pivot(pose));
            let mut gear_entity = frame.spawn((
                Motion::Fitting(drive),
                Mesh3d(self.fittings[gear as usize].clone()),
                paint.clone(),
                gear_pose,
            ));
            if gear == Equipment::Radiator
                && let Some(i) = index
            {
                gear_entity.insert(i);
            }
        });
    }
}

pub struct ScenePlugin;
impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "sky.wgsl");
        embedded_asset!(app, "assets/nebula.jpg");
        embedded_asset!(app, "hull.wgsl");
        app.insert_resource(bevy::light::DirectionalLightShadowMap { size: 2048 });
        embedded_asset!(app, "assets/2k_earth_daymap.jpg");
        embedded_asset!(app, "assets/2k_earth_clouds.jpg");
        app.init_resource::<City>()
            .init_resource::<Preview>()
            .add_plugins((
                MaterialPlugin::<Space>::default(),
                MaterialPlugin::<Hull>::default(),
            ))
            .add_systems(Startup, setup)
            .add_systems(
                PostUpdate,
                reticle
                    .after(TransformSystems::Propagate)
                    .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            )
            .add_systems(
                Update,
                (build, preview, sky).chain().after(crate::deck::DeckInput),
            )
            .add_systems(
                PostUpdate,
                animate
                    .after(crate::flight::track)
                    .before(TransformSystems::Propagate),
            );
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
        mode: Vec4::new(0., crate::flight::OVERVIEW_YAW, 0., 0.),
        map: server.load("embedded://terran/assets/2k_earth_daymap.jpg"),
        weather: server.load("embedded://terran/assets/2k_earth_clouds.jpg"),
        nebula: server.load("embedded://terran/assets/nebula.jpg"),
    });
    let dome = Sphere::new(1800.)
        .mesh()
        .uv(32, 16)
        .with_inverted_winding()
        .unwrap();
    commands.spawn((
        Motion::SpaceDome,
        bevy::light::NotShadowCaster,
        Mesh3d(meshes.add(dome)),
        MeshMaterial3d(space.clone()),
    ));
    let mut camera = commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 0.77,
            near: 0.04,
            far: 2400.,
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
    camera.insert((Msaa::Off, bevy::anti_alias::fxaa::Fxaa::default()));
    commands.spawn((
        Motion::Sun,
        DirectionalLight {
            shadows_enabled: true,
            shadow_depth_bias: 0.002,
            shadow_normal_bias: 1.1,
            ..default()
        },
        Transform::from_rotation(solar_attitude(0., Sky::BlackHole)),
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: if cfg!(feature = "webgl") { 1 } else { 2 },
            first_cascade_far_bound: 17.,
            maximum_distance: 54.,
            ..default()
        }
        .build(),
    ));
    let surface = |tint| Hull { tint };
    let paint = paints.add(surface(Vec4::ZERO));
    commands.insert_resource(Fleet {
        models: default(),
        shuttle: meshes.add(shipyard::shuttle()),
        joint: meshes.add(shipyard::joint()),
        mast: meshes.add(shipyard::mast()),
        vault_wing: meshes.add(shipyard::vault_wing()),
        inspection: [false, true].map(|lower| meshes.add(shipyard::inspection_boom(lower))),
        wings: [true, false].map(|compact| meshes.add(shipyard::power_wings(compact))),
        fittings: Equipment::ALL.map(|gear| meshes.add(shipyard::fitting(gear))),
        // Reuse a unit corridor for each route type while the sticks are moving.
        spans: Relation::ALL.map(|r| meshes.add(Lane(Vec3::ZERO, Vec3::Y * 8., r).mesh())),
        rings: default(),
        paint,
        valid: paints.add(surface(Vec4::new(0.04, 1.1, 1.8, 0.76))),
        invalid: paints.add(surface(Vec4::new(2., 0.11, 0.06, 0.84))),
        space,
    });
}

fn build(
    mut commands: Commands,
    city: Res<City>,
    mut fleet: ResMut<Fleet>,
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
    for node in &s.structures {
        let mut base = commands.spawn((
            Built::Structure(node.id),
            Transform::from_translation(node.position.into()),
        ));
        fleet.assemble(
            &mut meshes,
            &mut base,
            node.kind,
            &node.modules,
            paint.clone(),
            Some(node.id),
        );
    }
    for l in &s.links {
        let Some(route) = Route::plan(s, *l, None) else {
            continue;
        };
        for (start, end) in route.spans() {
            let lane = Lane(start, end, l.relation);
            if let Some(run) = lane.carriage() {
                commands.spawn((
                    Built::Span(*l),
                    Motion::Transit(run),
                    Mesh3d(fleet.shuttle.clone()),
                    paint.clone(),
                ));
            }
            commands.spawn((
                Built::Span(*l),
                Mesh3d(meshes.add(lane.mesh())),
                paint.clone(),
            ));
        }
        for p in route.joints() {
            commands.spawn((
                Built::Span(*l),
                Mesh3d(fleet.joint.clone()),
                paint.clone(),
                Transform::from_translation(p),
            ));
        }
    }
}

fn sky(city: Res<City>, draft: Res<Preview>, fleet: Res<Fleet>, mut skies: ResMut<Assets<Space>>) {
    let mode = draft.sky.unwrap_or(city.0.sky) as u32 as f32;
    if (draft.is_changed() || city.is_changed())
        && skies.get(&fleet.space).is_some_and(|s| s.mode.x != mode)
        && let Some(space) = skies.get_mut(&fleet.space)
    {
        space.mode.x = mode;
    }
}

impl Ghost {
    fn changed_routes(self, city: &Station) -> Vec<(Link, Route)> {
        let id = self.moving.unwrap_or_else(|| city.next_structure_id());
        let count = city.get(id).map_or(0, |n| n.modules.len());
        let dock = Dock::new(self.position, self.kind, count);
        let new_edge = self.attachment.map(|a| a.link(id));
        city.links
            .iter()
            .copied()
            .chain(new_edge)
            .filter_map(|link| {
                let next = Route::plan(city, link, Some((id, dock)))?;
                let changed = link.from == id
                    || link.to == id
                    || Some(&next) != Route::plan(city, link, None).as_ref();
                changed.then_some((link, next))
            })
            .collect()
    }
}

fn preview(
    mut commands: Commands,
    city: Res<City>,
    draft: Res<Preview>,
    mut fleet: ResMut<Fleet>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut built: Query<(&Built, &mut Visibility)>,
    ghosts: Query<Entity, With<Blueprint>>,
) {
    if !draft.is_changed() && !city.is_changed() {
        return;
    }
    for entity in &ghosts {
        commands.entity(entity).despawn();
    }
    let moving = draft.placement.and_then(|g| g.moving);
    let routes = draft
        .placement
        .map(|g| g.changed_routes(&city.0))
        .unwrap_or_default();
    for (built, mut visible) in &mut built {
        let affected = draft.workshop.is_some()
            || match built {
                Built::Structure(n) => Some(*n) == moving,
                Built::Span(l) => routes.iter().any(|(link, _)| link == l),
            };
        *visible = if affected {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    if let Some(view) = &draft.workshop
        && let Some(node) = city.0.get(view.owner)
    {
        let mut base =
            commands.spawn((Blueprint, Transform::from_translation(node.position.into())));
        let paint = MeshMaterial3d(fleet.paint.clone());
        fleet.assemble(
            &mut meshes,
            &mut base,
            node.kind,
            &view.modules,
            paint,
            None,
        );
    }
    if let Some(ghost) = draft.placement {
        let color = if ghost.valid {
            &fleet.valid
        } else {
            &fleet.invalid
        };
        for (link, route) in routes {
            for (a, b) in route.spans() {
                let delta = b - a;
                commands.spawn((
                    Blueprint,
                    bevy::light::NotShadowCaster,
                    Mesh3d(fleet.spans[link.relation as usize].clone()),
                    MeshMaterial3d(color.clone()),
                    Transform::from_translation(a)
                        .with_rotation(Lane::orientation(delta))
                        .with_scale(Vec3::new(0.83, delta.length() / 8., 0.83)),
                ));
            }
        }
        let mut base = commands.spawn((Blueprint, Transform::from_translation(ghost.position)));
        let modules = ghost
            .moving
            .and_then(|id| city.0.get(id))
            .map_or(&[][..], |n| n.modules.as_slice());
        let paint = MeshMaterial3d(color.clone());
        fleet.assemble(&mut meshes, &mut base, ghost.kind, modules, paint, None);
    }
}

/// Hit the actual station skin, then walk back to its one software service.
/// A shuttle or a corridor can cross the reticle without stealing focus.
fn reticle(
    mut flight: ResMut<crate::flight::Flight>,
    preview: Res<Preview>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    built: Query<&Built>,
    parents: Query<&ChildOf>,
    mut meshes: MeshRayCast,
) {
    if preview.workshop.is_some() || preview.placement.is_some() {
        return;
    }
    if flight.locked && !flight.overview {
        flight.aim = None;
        return;
    }
    let owner = |mut entity: Entity| loop {
        if let Ok(b) = built.get(entity) {
            return match b {
                Built::Structure(id) => Some(*id),
                Built::Span(_) => None,
            };
        }
        entity = parents.get(entity).ok()?.parent();
    };
    let filter = |entity| owner(entity).is_some();
    let settings = MeshRayCastSettings::default()
        .with_visibility(RayCastVisibility::Visible)
        .with_filter(&filter);
    let ray = Ray3d::new(camera.translation(), camera.forward());
    flight.aim = meshes
        .cast_ray(ray, &settings)
        .first()
        .and_then(|(hit, _)| owner(*hit));
    if !flight.locked {
        flight.selected = flight.aim;
    }
}

// Compressed, bounded change in solar elevation relative to the city.
// Bevy directional lights shine along local -Z. The cells face local +Z.
fn solar_attitude(t: f32, sky: Sky) -> Quat {
    let season = (t * 0.032).sin();
    let roll = if sky == Sky::Sun {
        std::f32::consts::PI - 0.802 - 0.061 * season
    } else {
        -0.87 - 0.13 * season
    };
    Quat::from_rotation_x(roll)
}

fn animate(
    time: Res<Time>,
    city: Res<City>,
    camera: Single<&Transform, With<Camera3d>>,
    preview: Res<Preview>,
    mut rotation: Local<Option<Quat>>,
    mut objects: Query<(&Motion, &mut Transform), Without<Camera3d>>,
) {
    let t = time.elapsed_secs();
    let sun = solar_attitude(t, preview.sky.unwrap_or(city.0.sky));
    let tilt = Quat::from_rotation_x(station::RING_TILT);
    // In flight both decks are bolted together, with fixed pressure ports.
    // The isolated workshop can turn the entire assembly to show a module.
    *rotation = preview.workshop.as_ref().map(|view| {
        rotation.unwrap_or_default().slerp(
            view.wheel_rotation().unwrap_or_default(),
            1. - (-time.delta_secs() * 8.).exp(),
        )
    });
    let aim = rotation.unwrap_or_default();
    for (motion, mut pose) in &mut objects {
        match motion {
            Motion::SpaceDome => pose.translation = camera.translation,
            Motion::Sun => pose.rotation = sun,
            Motion::Habitat => pose.rotation = tilt * aim * tilt.inverse(),
            Motion::Fitting(drive) => pose.rotation = drive.point(tilt * aim, sun, t),
            Motion::Transit(run) => *pose = run.pose(t),
            Motion::Inspect(rail, lower) => *pose = rail.pose(t, *lower),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_an_unconnected_station_previews_the_detour_before_saving() {
        let mut city = Station::default();
        let link = Link {
            from: 3,
            to: 5,
            relation: Relation::Reads,
        };
        city.links = vec![link];
        city.structures.retain(|n| [1, 3, 5].contains(&n.id));
        city.structures[0].position = [16., 0., 0.];
        city.structures[1].position = [0., 0., 15.];
        city.structures[2].position = [0., 0., -15.];
        let ghost = Ghost {
            position: Vec3::ZERO,
            kind: Kind::Backend,
            moving: Some(1),
            anchor: None,
            attachment: None,
            valid: true,
        };
        let before = city.clone();
        let draft = ghost.changed_routes(&city);
        assert_eq!(city, before);
        assert_eq!(draft.len(), 1);
        city.apply(station::Command {
            revision: city.revision,
            edit: station::Edit::Move(1, [0.; 3]),
        })
        .unwrap();
        assert_eq!(draft[0].1, Route::plan(&city, link, None).unwrap());
        assert!(ghost.changed_routes(&city).is_empty());
        assert_eq!(city.links, before.links);
    }

    #[test]
    fn refits_stay_inside_each_service_site_at_both_solar_extremes() {
        let meshes = Equipment::ALL.map(shipyard::fitting);
        let tilt = Quat::from_rotation_x(station::RING_TILT);
        for kind in Kind::ALL {
            let (frame, socket) = match kind {
                Kind::Backend => (tilt, shipyard::ring_socket as fn(usize, usize) -> Transform),
                Kind::Database => (
                    Quat::IDENTITY,
                    shipyard::vault_socket as fn(usize, usize) -> Transform,
                ),
                Kind::Frontend => (
                    Quat::IDENTITY,
                    shipyard::wing_socket as fn(usize, usize) -> Transform,
                ),
            };
            for count in 0..=station::MAX_MODULES {
                let bounds = Vec3::from(kind.clearance(count));
                let mut bays = (0..count).map(|i| socket(count, i)).collect::<Vec<_>>();
                if kind == Kind::Backend {
                    bays.extend(shipyard::power_ports(count));
                }
                for (i, &pose) in bays.iter().enumerate() {
                    for gear in Equipment::ALL {
                        if i >= count && gear != Equipment::Solar {
                            continue;
                        }
                        let drive = Drive {
                            gear,
                            base: pose.rotation,
                            on_ring: kind == Kind::Backend,
                            phase: i as f32 * 2.36,
                        };
                        let positions = meshes[gear as usize]
                            .attribute(Mesh::ATTRIBUTE_POSITION)
                            .unwrap()
                            .as_float3()
                            .unwrap();
                        let origin = frame * drive.pivot(pose);
                        for turn in 0..4 {
                            let t = std::f32::consts::FRAC_PI_2 * (2 * turn + 1) as f32 / 0.032;
                            let sky = if turn < 2 { Sky::Earth } else { Sky::Sun };
                            let attitude = solar_attitude(t, sky);
                            let q = Mat3::from_quat(frame * drive.point(frame, attitude, t));
                            for &point in positions {
                                let p = origin + q * Vec3::from(point);
                                assert!(
                                    p.abs().cmple(bounds).all(),
                                    "{kind:?} {count} {gear:?} at {i}, {p} vs {bounds}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn solar_faces_and_radiator_edges_track_the_same_sun() {
        for i in 0..96 {
            let t = i as f32 * 3.1;
            let sun = solar_attitude(t, if i % 2 == 0 { Sky::Sun } else { Sky::Earth });
            let wheel = Quat::from_rotation_x(station::RING_TILT) * Quat::from_rotation_y(t * 0.13);
            for (on_ring, base) in [
                (true, shipyard::ring_socket(7, i % 7)),
                (false, shipyard::wing_socket(3, i % 3)),
                (false, shipyard::vault_socket(4, i % 4)),
            ] {
                for gear in [Equipment::Solar, Equipment::Radiator] {
                    let drive = Drive {
                        gear,
                        base: base.rotation,
                        on_ring,
                        phase: 0.,
                    };
                    let frame = if on_ring { wheel } else { Quat::IDENTITY };
                    let normal = frame * drive.point(wheel, sun, t) * Vec3::Z;
                    let incidence = normal.dot(sun * Vec3::Z);
                    let expected = if gear == Equipment::Solar { 1. } else { 0. };
                    assert!((incidence - expected).abs() < 0.00001);
                }
            }
        }
    }

    #[test]
    fn reticle_selects_the_owning_service_through_the_wheel_and_over_its_rim() {
        use bevy::{camera::primitives::MeshAabb, ecs::system::RunSystemOnce};
        bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Preview>();
        world.init_resource::<crate::flight::Flight>();
        world.resource_mut::<crate::flight::Flight>().locked = false;
        let camera = world
            .spawn((
                Camera3d::default(),
                GlobalTransform::from(
                    Transform::from_xyz(0., 12., 0.).looking_at(Vec3::ZERO, Vec3::Z),
                ),
            ))
            .id();
        let ring = world.spawn(Built::Structure(1)).id();
        let build = |world: &mut World, mesh: Mesh, p: Vec3| {
            let aabb = mesh.compute_aabb().unwrap();
            let h = world.resource_mut::<Assets<Mesh>>().add(mesh);
            world
                .spawn((
                    Mesh3d(h),
                    aabb,
                    GlobalTransform::from_translation(p),
                    InheritedVisibility::VISIBLE,
                    ViewVisibility::default(),
                ))
                .id()
        };
        let mesh = build(&mut world, shipyard::habitat(8), Vec3::ZERO);
        world.entity_mut(mesh).insert(ChildOf(ring));
        let distant = build(
            &mut world,
            shipyard::structure(Kind::Database, 2),
            -Vec3::Y * 8.,
        );
        world.entity_mut(distant).insert(Built::Structure(2));
        let shuttle = build(&mut world, shipyard::shuttle(), Vec3::Y * 4.);
        world
            .entity_mut(shuttle)
            .insert(Built::Span(station::Station::default().links[0]));
        world.run_system_once(reticle).unwrap();
        assert_eq!(world.resource::<crate::flight::Flight>().selected, Some(2));
        let p = shipyard::ring_socket(8, 0).translation;
        let mount = build(&mut world, shipyard::fitting(Equipment::Dish), p);
        world.entity_mut(mount).insert(ChildOf(mesh));
        world.entity_mut(camera).insert(GlobalTransform::from(
            Transform::from_translation(p + Vec3::Y * 9.).looking_at(p, Vec3::Z),
        ));
        world.run_system_once(reticle).unwrap();
        assert_eq!(world.resource::<crate::flight::Flight>().selected, Some(1));
    }

    #[test]
    fn close_up_follows_each_bay_in_its_family() {
        let city = Station::default();
        let mut workshop = Workshop {
            owner: 1,
            modules: city.structures[0].modules.clone(),
            selected: None,
        };
        assert!(workshop.focus(Kind::Backend).is_none());
        workshop.selected = Some(0);
        let front = workshop.focus(Kind::Backend).unwrap();
        let mut last = workshop.focus(Kind::Frontend).unwrap();
        for i in 1..workshop.modules.len() {
            workshop.selected = Some(i);
            assert!(workshop.focus(Kind::Backend).unwrap().distance(front) < 0.001);
            let p = workshop.focus(Kind::Frontend).unwrap();
            assert!(p.x > last.x);
            last = p;
            assert_eq!(
                workshop.focus(Kind::Database).unwrap().x.is_sign_positive(),
                i % 2 == 0
            );
        }
    }
}
