use crate::ScriptError;
use steel::SteelErr;
use steel::steel_vm::engine::Engine;
use steel::steel_vm::register_fn::RegisterFn;

macro_rules! register_commands {
    ($engine:expr, $($name:literal => $handler:path),+ $(,)?) => {
        $($engine.register_fn($name, $handler);)+
    };
}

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
    register_commands!(
        engine,
        "geo::point" => geo_point,
        "geo::point_complex" => geo_point_complex,
        "geo::line_through" => geo_relation,
        "geo::intersection" => geo_relation,
        "geo::intersection" => geo_relation_indexed,
        "geo::tangent" => geo_relation_indexed,
        "geo::tangent_from_point" => geo_relation_indexed,
        "geo::common_tangent" => geo_relation_indexed,
        "geo::pole" => geo_relation,
        "geo::pole_from_line" => geo_relation,
        "geo::polar" => geo_relation,
        "geo::polar_from_point" => geo_relation,
        "geo::polar_conic" => geo_polar_conic,
        "geo::tangent_point" => geo_relation,
        "geo::tangent_at_point" => geo_relation,
        "geo::parallel_through" => geo_relation,
        "geo::perpendicular_through" => geo_relation,
        "geo::perpendicular_foot" => geo_relation,
        "geo::move_line" => geo_move_line,
        "geo::point_on_locus" => geo_point_on_locus,
        "geo::move_point_on_locus" => geo_move_point_on_locus,
        "geo::point_on_locus_complex" => geo_point_on_locus_complex,
        "geo::move_point_on_locus_complex" => geo_move_point_on_locus_complex,
        "geo::translate_filled_polygon" => geo_move_line,
    );
}

fn register_derived_commands(engine: &mut Engine) {
    register_commands!(
        engine,
        "geo::segment" => geo_relation,
        "geo::ray" => geo_relation,
        "geo::vector" => geo_relation,
        "geo::midpoint" => geo_relation,
        "geo::perpendicular_bisector" => geo_relation,
        "geo::circle_center_point" => geo_relation,
        "geo::circle_diameter" => geo_relation,
        "geo::semicircle" => geo_relation,
        "geo::angle_bisector" => geo_angle_bisector,
        "geo::filled_polygon" => geo_angle_bisector,
        "geo::polygon_area" => geo_polygon_area,
        "geo::translated_polygon" => geo_translated_polygon,
        "geo::regular_polygon" => geo_regular_polygon,
        "geo::circle_center_radius" => geo_circle_radius,
        "geo::circle_three_points" => geo_angle_bisector,
        "geo::circular_arc" => geo_angle_bisector,
        "geo::circular_sector" => geo_angle_bisector,
        "geo::line_angle_bisectors" => geo_line_angle_bisectors,
        "geo::triangle_center" => geo_triangle_center,
        "geo::etc_center" => geo_etc_center,
        "geo::etc_center_extraversion" => geo_etc_center_extraversion,
        "geo::reflect_line" => geo_relation,
        "geo::reflect_point" => geo_relation,
        "geo::translate" => geo_angle_bisector,
        "geo::rotate" => geo_five_labels,
        "geo::dilate" => geo_five_labels,
        "geo::rotate_pairs" => geo_six_labels,
    );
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
