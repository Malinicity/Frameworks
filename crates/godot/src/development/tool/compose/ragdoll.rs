//! `["create_ragdoll", node, [bone, toward, radius, mass, swing, twist], ..]`: the engine's
//! simulator under a skeleton, with a physical bone, capsule and joint for each row. The
//! engine alone runs them.

use super::act::{authored, text};
use super::{Scene, Stop};
use godot::classes::physical_bone_3d::JointType;
use godot::classes::{
    CapsuleShape3D, CollisionShape3D, Node, Node3D, PhysicalBone3D, PhysicalBoneSimulator3D,
    Skeleton3D,
};
use godot::prelude::*;

/// Where a node stands from the root of the scene, which is not in a tree here.
fn placed(node: &Gd<Node>) -> Transform3D {
    let above = node.get_parent();
    let above = above.map_or(Transform3D::IDENTITY, |held| placed(&held));
    match node.clone().try_cast::<Node3D>() {
        Ok(held) => above * held.get_transform(),
        Err(_) => above,
    }
}

/// A joint keeps its angles in radians: give the degrees that are read back unchanged, or
/// the saved scene would not say the same when it is read again.
fn angle(body: &mut Gd<PhysicalBone3D>, property: &str, degrees: f64) {
    let mut held = degrees.to_variant();
    for _ in 0..8 {
        body.set(property, &held);
        let read = body.get(property);
        if read == held {
            break;
        }
        held = read;
    }
}

/// The joint's offset and its rotation are one basis kept two ways, and reading a scene
/// sets one after the other: do the same until neither changes.
fn settle(body: &mut Gd<PhysicalBone3D>) {
    const HELD: [&str; 2] = ["joint_offset", "joint_rotation"];
    for _ in 0..8 {
        let before = HELD.map(|property| body.get(property));
        for (property, value) in HELD.iter().zip(&before) {
            body.set(*property, value);
        }
        if HELD.map(|property| body.get(property)) == before {
            break;
        }
    }
}

/// The body of one row.
fn body(
    skeleton: &Gd<Skeleton3D>,
    world: Transform3D,
    row: &VarArray,
) -> Result<(Gd<PhysicalBone3D>, Gd<CollisionShape3D>), String> {
    let name = |at: usize| row.get(at).map(|held| held.to_string());
    let number = |at: usize| {
        let held = row.get(at).and_then(|held| held.try_to::<f64>().ok());
        held.ok_or_else(|| String::from("a row of a ragdoll is not well formed"))
    };
    let found = |wanted: &str| {
        let index = skeleton.find_bone(wanted);
        (index >= 0)
            .then_some(index)
            .ok_or_else(|| ["the skeleton has no bone ", wanted].concat())
    };
    let (Some(asked), Some(toward)) = (name(0), name(1)) else {
        return Err(String::from("a row of a ragdoll is not well formed"));
    };
    let bone = found(&asked)?;
    let (radius, mass) = (number(2)? as f32, number(3)? as f32);
    let toward = match toward.as_str() {
        "" => skeleton.get_bone_children(bone).get(0),
        wanted => Some(found(wanted)?),
    };
    let own = world * skeleton.get_bone_global_rest(bone);
    let tip = toward.map(|held| (world * skeleton.get_bone_global_rest(held)).origin);
    // The last bone of a chain has no tip: its capsule carries on from the parent.
    let span = tip.map_or_else(
        || {
            let parent = skeleton.get_bone_parent(bone);
            let from =
                (parent >= 0).then(|| (world * skeleton.get_bone_global_rest(parent)).origin);
            let away = from.map(|held| (own.origin - held).try_normalized());
            let long = 2.0 * radius;
            away.flatten()
                .map_or_else(|| Vector3::UP * long, |held| held * long)
        },
        |held| held - own.origin,
    );
    let length = span.length();
    let along = span
        .try_normalized()
        .ok_or_else(|| ["the bone ", &asked, " reaches nowhere"].concat())?;
    let helper = if along.y.abs() < 0.9 {
        Vector3::UP
    } else {
        Vector3::RIGHT
    };
    let side = along.cross(helper).normalized();
    let basis = Basis::from_cols(side, along, side.cross(along));
    // The offset takes up the scale of the skeleton and of the bone, so the body has none.
    let offset = own.affine_inverse() * Transform3D::new(basis, own.origin + span / 2.0);

    let mut capsule = CapsuleShape3D::new_gd();
    let radius = radius.min(length / 2.0);
    capsule.set_radius(radius);
    capsule.set_height(length);
    let mut shape = CollisionShape3D::new_alloc();
    shape.set_name("Shape");
    shape.set_shape(&capsule);
    let mut made = PhysicalBone3D::new_alloc();
    made.set_name(&["Physical Bone ", &asked.replace([':', '/', '.'], "_")].concat());
    made.set("bone_name", &GString::from(asked.as_str()).to_variant());
    made.set_body_offset(offset);
    // The joint is at the head of the bone and twists about its length: a cone twists
    // about its X axis, which this turns onto the capsule's.
    let turn = Basis::from_cols(Vector3::UP, Vector3::LEFT, Vector3::BACK);
    let head = offset.affine_inverse().origin;
    made.set_joint_offset(Transform3D::new(turn, head));
    made.set_joint_type(JointType::CONE);
    angle(&mut made, "joint_constraints/swing_span", number(4)?);
    angle(&mut made, "joint_constraints/twist_span", number(5)?);
    made.set_mass(mass);
    settle(&mut made);
    Ok((made, shape))
}

pub(super) fn create(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let at = text(edit, 1)?;
    let node = authored(scene, &at)?;
    let failed = |why: &str| Stop::Failed(["tool: ", &at, ": ", why].concat());
    let skeleton = node.try_cast::<Skeleton3D>();
    let mut skeleton = skeleton.map_err(|_| failed("it is not a Skeleton3D"))?;
    let held = skeleton.get_children();
    if held
        .iter_shared()
        .any(|child| child.try_cast::<PhysicalBoneSimulator3D>().is_ok())
    {
        return Err(failed("it has a PhysicalBoneSimulator3D already"));
    }
    let world = placed(&skeleton.clone().upcast::<Node>());
    // Every row is read before anything is added.
    let mut bodies = Vec::new();
    for index in 2..edit.len() {
        let row = edit
            .get(index)
            .and_then(|held| held.try_to::<VarArray>().ok());
        let row = row.ok_or_else(|| failed("a row is not well formed"))?;
        bodies.push(body(&skeleton, world, &row).map_err(|why| failed(&why))?);
    }
    if bodies.is_empty() {
        return Err(failed("a ragdoll needs one bone at least"));
    }
    let mut simulator = PhysicalBoneSimulator3D::new_alloc();
    simulator.set_name("Ragdoll");
    skeleton.add_child(&simulator);
    simulator.set_owner(&scene.root);
    let mut added = vec![simulator.clone().upcast::<Node>()];
    for (mut body, mut shape) in bodies {
        simulator.add_child(&body);
        body.set_owner(&scene.root);
        body.add_child(&shape);
        shape.set_owner(&scene.root);
        added.push(body.upcast());
    }
    for made in added {
        let place = super::super::place(&scene.root, &made);
        scene.row(&place, "added", String::new(), made.get_class().to_string());
    }
    Ok(())
}
