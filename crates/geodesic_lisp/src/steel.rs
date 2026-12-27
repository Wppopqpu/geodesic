use crate::ScriptError;
use steel::SteelErr;
use steel::steel_vm::engine::Engine;
use steel::steel_vm::register_fn::RegisterFn;

pub(super) fn validate_with_steel(source: String) -> Result<(), ScriptError> {
    validation_engine()
        .compile_and_run_raw_program(source)
        .map(|_| ())
        .map_err(|error| steel_error(&error))
}

/// Builds a throwaway engine whose registered stubs type-check one script.
fn validation_engine() -> Engine {
    let mut engine = Engine::new();
    register_primitive_commands(&mut engine);
    register_derived_commands(&mut engine);
    engine
}

fn register_primitive_commands(engine: &mut Engine) {
    engine.register_fn("geo::point", geo_point);
    engine.register_fn("geo::point_complex", geo_point_complex);
    engine.register_fn("geo::line_through", geo_relation);
    engine.register_fn("geo::intersection", geo_relation);
    engine.register_fn("geo::intersection", geo_relation_indexed);
    engine.register_fn("geo::tangent", geo_relation_indexed);
    engine.register_fn("geo::tangent_from_point", geo_relation_indexed);
    engine.register_fn("geo::common_tangent", geo_relation_indexed);
    engine.register_fn("geo::pole", geo_relation);
    engine.register_fn("geo::pole_from_line", geo_relation);
    engine.register_fn("geo::polar", geo_relation);
    engine.register_fn("geo::polar_from_point", geo_relation);
    engine.register_fn("geo::polar_conic", geo_polar_conic);
    engine.register_fn("geo::tangent_point", geo_relation);
    engine.register_fn("geo::tangent_at_point", geo_relation);
    engine.register_fn("geo::parallel_through", geo_relation);
    engine.register_fn("geo::perpendicular_through", geo_relation);
    engine.register_fn("geo::perpendicular_foot", geo_relation);
    engine.register_fn("geo::move_line", geo_move_line);
    engine.register_fn("geo::point_on_locus", geo_point_on_locus);
    engine.register_fn("geo::move_point_on_locus", geo_move_point_on_locus);
    engine.register_fn("geo::point_on_locus_complex", geo_point_on_locus_complex);
    engine.register_fn(
        "geo::move_point_on_locus_complex",
        geo_move_point_on_locus_complex,
    );
    engine.register_fn("geo::translate_filled_polygon", geo_move_line);
}

fn register_derived_commands(engine: &mut Engine) {
    for name in [
        "geo::segment",
        "geo::ray",
        "geo::vector",
        "geo::midpoint",
        "geo::perpendicular_bisector",
        "geo::circle_center_point",
        "geo::circle_diameter",
        "geo::semicircle",
    ] {
        engine.register_fn(name, geo_relation);
    }
    engine.register_fn("geo::angle_bisector", geo_angle_bisector);
    engine.register_fn("geo::filled_polygon", geo_angle_bisector);
    engine.register_fn("geo::polygon_area", geo_polygon_area);
    engine.register_fn("geo::translated_polygon", geo_translated_polygon);
    engine.register_fn("geo::regular_polygon", geo_regular_polygon);
    engine.register_fn("geo::circle_center_radius", geo_circle_radius);
    for name in [
        "geo::circle_three_points",
        "geo::circular_arc",
        "geo::circular_sector",
    ] {
        engine.register_fn(name, geo_angle_bisector);
    }
    engine.register_fn("geo::line_angle_bisectors", geo_line_angle_bisectors);
    engine.register_fn("geo::triangle_center", geo_triangle_center);
    engine.register_fn("geo::etc_center", geo_etc_center);
    engine.register_fn("geo::etc_center_extraversion", geo_etc_center_extraversion);
    for name in ["geo::reflect_line", "geo::reflect_point"] {
        engine.register_fn(name, geo_relation);
    }
    engine.register_fn("geo::translate", geo_angle_bisector);
    for name in ["geo::rotate", "geo::dilate"] {
        engine.register_fn(name, geo_five_labels);
    }
    engine.register_fn("geo::rotate_pairs", geo_six_labels);
}

fn steel_error(error: &SteelErr) -> ScriptError {
    ScriptError::Steel(error.to_string())
}

fn geo_point(_: String, _: f64, _: f64) {}
fn geo_point_complex(_: String, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64) {}
fn geo_relation(_: String, _: String, _: String) {}
fn geo_polar_conic(_: String, _: String, _: String, _: String) {}
fn geo_relation_indexed(_: String, _: String, _: String, _: isize) {}
fn geo_polygon_area(_: String, _: String) {}
fn geo_translated_polygon(_: String, _: String, _: f64, _: f64) {}
fn geo_angle_bisector(_: String, _: String, _: String, _: String) {}
fn geo_circle_radius(_: String, _: String, _: f64) {}
fn geo_line_angle_bisectors(_: String, _: String, _: String, _: String) {}
fn geo_triangle_center(_: String, _: String, _: String, _: String, _: f64, _: f64, _: f64) {}
fn geo_etc_center(_: String, _: isize, _: String, _: String, _: String) {}
fn geo_etc_center_extraversion(_: String, _: isize, _: String, _: String, _: String, _: String) {}
fn geo_move_line(_: String, _: f64, _: f64) {}
fn geo_point_on_locus(_: String, _: String, _: f64) {}
fn geo_move_point_on_locus(_: String, _: f64) {}
fn geo_point_on_locus_complex(_: String, _: String, _: f64, _: f64) {}
fn geo_move_point_on_locus_complex(_: String, _: f64, _: f64) {}
fn geo_regular_polygon(_: String, _: String, _: String, _: isize) {}
fn geo_five_labels(_: String, _: String, _: String, _: String, _: String) {}
fn geo_six_labels(_: String, _: String, _: String, _: String, _: String, _: String) {}
