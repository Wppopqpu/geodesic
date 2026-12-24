use crate::{
    Construction, GeoCommand, GeometricObject, Label, LocusParameter, ProjectiveLine,
    ProjectivePoint,
};

mod builtin;
mod conic;
mod history;
mod history_differential;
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

/// A triangle `A`, `B`, `C` with filled polygon `P`.
fn triangle_polygon() -> Construction {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddFilledPolygon {
            label: label("P"),
            vertices: vec![label("A"), label("B"), label("C")],
        })
        .expect("polygon");
    construction
}

fn filled_polygon_vertex(
    construction: &Construction,
    name: &str,
    index: usize,
) -> crate::RealAffinePoint {
    let Some(GeometricObject::FilledPolygon(polygon)) = construction
        .evaluate()
        .expect("snapshot")
        .object(&label(name))
    else {
        panic!("polygon");
    };
    polygon.vertices()[index]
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
