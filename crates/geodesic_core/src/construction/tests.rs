use crate::{
    Construction, GeoCommand, GeometricObject, Label, LocusParameter, ProjectiveLine,
    ProjectivePoint,
};

mod builtin;
mod conic;
mod history;
mod intersection;
mod locus;
mod polygon;
mod straight;
mod transform;

fn label(value: &str) -> Label {
    Label::parse(value).expect("test labels are valid")
}

fn add_point(construction: &mut Construction, name: &str, x: f64, y: f64) {
    construction
        .apply(GeoCommand::AddPoint {
            label: label(name),
            point: ProjectivePoint::real_affine(x, y),
        })
        .expect("point");
}

fn add_circle(construction: &mut Construction, name: &str, center: &str, through: &str) {
    construction
        .apply(GeoCommand::AddCircleCenterPoint {
            label: label(name),
            center: label(center),
            point: label(through),
        })
        .expect("circle");
}

fn point_at(construction: &Construction, name: &str) -> ProjectivePoint {
    let Some(GeometricObject::Point(point)) = construction
        .evaluate()
        .expect("evaluation")
        .object(&label(name))
    else {
        panic!("point");
    };
    point
}

fn line_at(construction: &Construction, name: &str) -> ProjectiveLine {
    let Some(GeometricObject::Line(line)) = construction
        .evaluate()
        .expect("evaluation")
        .object(&label(name))
    else {
        panic!("line");
    };
    line
}
