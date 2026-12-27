use crate::geodesic_core::{GeometricObject, GeometrySnapshot, Label, ObjectDefinition};
use crate::geodesic_document::Project;

use crate::state::ActiveTool;

/// How a command argument is completed in the command bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArgKind {
    /// A label for a new object.
    NewLabel,
    /// Any existing object label.
    AnyObject,
    /// A point label.
    Point,
    /// A line, segment, or ray.
    StraightLocus,
    /// A line, segment, ray, or circle.
    PointPath,
    /// A conic.
    Conic,
    /// A point constrained to a locus.
    ConstrainedPoint,
    /// A filled polygon.
    Polygon,
    /// A free point or line, for `:move`.
    Movable,
    /// A finite number.
    Number,
    /// Free text such as a mark kind or caption.
    Text,
}

impl ArgKind {
    /// Short description shown by signature help.
    pub(super) const fn description(self) -> &'static str {
        match self {
            Self::NewLabel => "new label",
            Self::AnyObject => "any object",
            Self::Point => "point",
            Self::StraightLocus => "line, segment, or ray",
            Self::PointPath => "line, segment, ray, or circle",
            Self::Conic => "conic",
            Self::ConstrainedPoint => "point on a locus",
            Self::Polygon => "filled polygon",
            Self::Movable => "free point or line",
            Self::Number => "number",
            Self::Text => "text",
        }
    }

    /// Whether the argument names an existing object.
    pub(super) const fn is_object(self) -> bool {
        !matches!(self, Self::NewLabel | Self::Number | Self::Text)
    }

    /// Whether an existing object is a valid value for this argument.
    pub(super) fn accepts(
        self,
        project: &Project,
        snapshot: &GeometrySnapshot,
        label: &Label,
    ) -> bool {
        let object = snapshot.object(label);
        match self {
            Self::NewLabel | Self::Number | Self::Text => false,
            Self::AnyObject => true,
            Self::Point => matches!(object, Some(GeometricObject::Point(_))),
            Self::StraightLocus => matches!(
                object,
                Some(
                    GeometricObject::Line(_)
                        | GeometricObject::Segment(_)
                        | GeometricObject::Ray(_)
                ),
            ),
            Self::PointPath => matches!(
                object,
                Some(
                    GeometricObject::Line(_)
                        | GeometricObject::Segment(_)
                        | GeometricObject::Ray(_)
                        | GeometricObject::Conic(_)
                ),
            ),
            Self::Conic => matches!(object, Some(GeometricObject::Conic(_))),
            Self::ConstrainedPoint => {
                matches!(object, Some(GeometricObject::Point(_)))
                    && project
                        .construction
                        .definitions()
                        .any(|(candidate, definition)| {
                            candidate == label
                                && matches!(definition, ObjectDefinition::PointOnLocus { .. })
                        })
            }
            Self::Polygon => matches!(object, Some(GeometricObject::FilledPolygon(_))),
            Self::Movable => project
                .construction
                .definitions()
                .any(|(candidate, definition)| {
                    candidate == label
                        && matches!(
                            definition,
                            ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_),
                        )
                }),
        }
    }
}

/// One command-bar entry: name, usage line, and argument kinds.
pub(super) struct CommandSpec {
    pub(super) name: &'static str,
    pub(super) usage: &'static str,
    pub(super) arguments: &'static [ArgKind],
    /// Whether the last argument kind repeats (polygon vertices).
    pub(super) variadic: bool,
}

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "export",
        usage: "usage: :export svg|png [as]",
        arguments: &[ArgKind::Text, ArgKind::Text],
        variadic: false,
    },
    CommandSpec {
        name: "point",
        usage: "usage: :point label x y",
        arguments: &[ArgKind::NewLabel, ArgKind::Number, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "line",
        usage: "usage: :line label point_a point_b",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "segment",
        usage: "usage: :segment label start end",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "ray",
        usage: "usage: :ray label origin through",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "vector",
        usage: "usage: :vector label start end",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "filled_polygon",
        usage: "usage: :filled_polygon label vertex_a vertex_b vertex_c [vertices...]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: true,
    },
    CommandSpec {
        name: "regular_polygon",
        usage: "usage: :regular_polygon label first second sides",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "polygon_area",
        usage: "usage: :polygon_area label polygon",
        arguments: &[ArgKind::NewLabel, ArgKind::Polygon],
        variadic: false,
    },
    CommandSpec {
        name: "translate_filled_polygon",
        usage: "usage: :translate_filled_polygon polygon dx dy",
        arguments: &[ArgKind::Polygon, ArgKind::Number, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "translated_polygon",
        usage: "usage: :translated_polygon label polygon dx dy",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Polygon,
            ArgKind::Number,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "reflect_line",
        usage: "usage: :reflect_line label object axis",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::StraightLocus,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "reflect_point",
        usage: "usage: :reflect_point label object center",
        arguments: &[ArgKind::NewLabel, ArgKind::AnyObject, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "translate",
        usage: "usage: :translate label object from to",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "rotate",
        usage: "usage: :rotate label object center from to",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "rotate_pairs",
        usage: "usage: :rotate_pairs label object first first_image second second_image",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "dilate",
        usage: "usage: :dilate label object center from to",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "circle_center_point",
        usage: "usage: :circle_center_point label center point",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "circle_diameter",
        usage: "usage: :circle_diameter label first second",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "circle_center_radius",
        usage: "usage: :circle_center_radius label center radius",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "circle_three_points",
        usage: "usage: :circle_three_points label first second third",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "conic_five_points",
        usage: "usage: :conic_five_points label first second third fourth fifth",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "ellipse",
        usage: "usage: :ellipse label first_focus second_focus point",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "hyperbola",
        usage: "usage: :hyperbola label first_focus second_focus point",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "parabola",
        usage: "usage: :parabola label focus directrix",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::StraightLocus],
        variadic: false,
    },
    CommandSpec {
        name: "center",
        usage: "usage: :center label conic",
        arguments: &[ArgKind::NewLabel, ArgKind::Conic],
        variadic: false,
    },
    CommandSpec {
        name: "pole",
        usage: "usage: :pole label line conic",
        arguments: &[ArgKind::NewLabel, ArgKind::StraightLocus, ArgKind::Conic],
        variadic: false,
    },
    CommandSpec {
        name: "polar",
        usage: "usage: :polar label point conic",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Conic],
        variadic: false,
    },
    CommandSpec {
        name: "polar_conic",
        usage: "usage: :polar_conic label reference target polar_lines|pole_locus",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Conic,
            ArgKind::Conic,
            ArgKind::Text,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "tangent_point",
        usage: "usage: :tangent_point label tangent conic",
        arguments: &[ArgKind::NewLabel, ArgKind::StraightLocus, ArgKind::Conic],
        variadic: false,
    },
    CommandSpec {
        name: "tangent_at_point",
        usage: "usage: :tangent_at_point label point conic",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Conic],
        variadic: false,
    },
    CommandSpec {
        name: "tangent",
        usage: "usage: :tangent label point conic [index]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Conic,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "common_tangent",
        usage: "usage: :common_tangent label first_conic second_conic [index]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Conic,
            ArgKind::Conic,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "circular_arc",
        usage: "usage: :circular_arc label center start end",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "circular_sector",
        usage: "usage: :circular_sector label center start end",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "semicircle",
        usage: "usage: :semicircle label start end",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "midpoint",
        usage: "usage: :midpoint label first second",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "etc_center",
        usage: "usage: :etc_center label id first second third [central|a|b|c]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Number,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Text,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "triangle_center",
        usage: "usage: :triangle_center label first second third u v w",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Number,
            ArgKind::Number,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "perpendicular_bisector",
        usage: "usage: :perpendicular_bisector label first second",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "perpendicular",
        usage: "usage: :perpendicular label point line",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::StraightLocus],
        variadic: false,
    },
    CommandSpec {
        name: "perpendicular_foot",
        usage: "usage: :perpendicular_foot label point line",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::StraightLocus],
        variadic: false,
    },
    CommandSpec {
        name: "parallel",
        usage: "usage: :parallel label point line",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::StraightLocus],
        variadic: false,
    },
    CommandSpec {
        name: "intersection",
        usage: "usage: :intersection label first second [branch]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::PointPath,
            ArgKind::PointPath,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "intersection_remaining",
        usage: "usage: :intersection_remaining label first second [n] [excluded...]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::PointPath,
            ArgKind::PointPath,
            ArgKind::Number,
            ArgKind::AnyObject,
        ],
        variadic: true,
    },
    CommandSpec {
        name: "angle_bisector",
        usage: "usage: :angle_bisector label first vertex second",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "line_angle_bisectors",
        usage: "usage: :line_angle_bisectors first_label second_label line_a line_b",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::NewLabel,
            ArgKind::StraightLocus,
            ArgKind::StraightLocus,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "point_on_locus",
        usage: "usage: :point_on_locus label line_segment_ray_or_circle parameter",
        arguments: &[ArgKind::NewLabel, ArgKind::PointPath, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "move_point_on_locus",
        usage: "usage: :move_point_on_locus label parameter",
        arguments: &[ArgKind::ConstrainedPoint, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "move",
        usage: "usage: :move free_point_or_line x y",
        arguments: &[ArgKind::Movable, ArgKind::Number, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "caption",
        usage: "usage: :caption label [latex]; omit latex to clear",
        arguments: &[ArgKind::AnyObject, ArgKind::Text],
        variadic: false,
    },
    CommandSpec {
        name: "mark",
        usage: "usage: :mark track point [ordinary|trivial|ignored]",
        arguments: &[ArgKind::AnyObject, ArgKind::Point, ArgKind::Text],
        variadic: false,
    },
    CommandSpec {
        name: "unmark",
        usage: "usage: :unmark track point",
        arguments: &[ArgKind::AnyObject, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "hide",
        usage: "usage: :hide label",
        arguments: &[ArgKind::AnyObject],
        variadic: false,
    },
    CommandSpec {
        name: "show",
        usage: "usage: :show label",
        arguments: &[ArgKind::AnyObject],
        variadic: false,
    },
    CommandSpec {
        name: "remove",
        usage: "usage: :remove label",
        arguments: &[ArgKind::AnyObject],
        variadic: false,
    },
    CommandSpec {
        name: "undo",
        usage: "usage: :undo",
        arguments: &[],
        variadic: false,
    },
    CommandSpec {
        name: "redo",
        usage: "usage: :redo",
        arguments: &[],
        variadic: false,
    },
];

impl CommandSpec {
    /// Argument kind at a zero-based position.
    ///
    /// Variadic commands repeat their final kind for later arguments.
    pub(super) fn argument_kind(&self, index: usize) -> Option<ArgKind> {
        self.arguments.get(index).copied().or_else(|| {
            self.variadic
                .then(|| self.arguments.last().copied())
                .flatten()
        })
    }
}

/// Whether the command bar knows a command name.
#[cfg(test)]
pub(crate) fn has_command(name: &str) -> bool {
    COMMANDS.iter().any(|spec| spec.name == name)
}

/// Command-bar names that cover a canvas tool.
pub(crate) fn commands_for_tool(tool: ActiveTool) -> &'static [&'static str] {
    match tool {
        ActiveTool::Move => &["move"],
        ActiveTool::Visibility => &["hide", "show"],
        ActiveTool::Mark => &["mark", "unmark"],
        ActiveTool::FilledPolygon => &["filled_polygon"],
        ActiveTool::RegularPolygon => &["regular_polygon"],
        ActiveTool::PolygonArea => &["polygon_area"],
        ActiveTool::Point => &["point"],
        ActiveTool::PointOnLocus => &["point_on_locus"],
        ActiveTool::EtcCenter => &["etc_center"],
        ActiveTool::Intersection => &["intersection"],
        ActiveTool::Tangent => &["tangent"],
        ActiveTool::Midpoint => &["midpoint", "center"],
        ActiveTool::Line => &["line"],
        ActiveTool::Segment => &["segment"],
        ActiveTool::Ray => &["ray"],
        ActiveTool::Vector => &["vector"],
        ActiveTool::Parallel => &["parallel"],
        ActiveTool::Perpendicular => &["perpendicular"],
        ActiveTool::PerpendicularFoot => &["perpendicular_foot"],
        ActiveTool::PerpendicularBisector => &["perpendicular_bisector"],
        ActiveTool::AngleBisector => &["angle_bisector"],
        ActiveTool::CircleCenterPoint => &["circle_center_point"],
        ActiveTool::CircleDiameter => &["circle_diameter"],
        ActiveTool::CircleThreePoints => &["circle_three_points"],
        ActiveTool::ConicFivePoints => &["conic_five_points"],
        ActiveTool::Polar => &["pole", "polar", "polar_conic"],
        ActiveTool::Ellipse => &["ellipse"],
        ActiveTool::Hyperbola => &["hyperbola"],
        ActiveTool::Parabola => &["parabola"],
        ActiveTool::CircularArc => &["circular_arc"],
        ActiveTool::CircularSector => &["circular_sector"],
        ActiveTool::Semicircle => &["semicircle"],
        ActiveTool::ReflectLine => &["reflect_line"],
        ActiveTool::ReflectPoint => &["reflect_point"],
        ActiveTool::Translate => &["translate"],
        ActiveTool::Rotate => &["rotate", "rotate_pairs"],
        ActiveTool::Dilate => &["dilate"],
    }
}

pub(crate) fn command_hint(source: &str) -> &'static str {
    let fields: Vec<_> = source
        .trim()
        .trim_start_matches(':')
        .split_whitespace()
        .collect();
    match fields.first().copied() {
        None => empty_command_hint(),
        Some(name) => COMMANDS.iter().find(|spec| spec.name == name).map_or(
            "unknown command; use a geometry command or :move, :undo, :redo",
            |spec| spec.usage,
        ),
    }
}

/// All known command names, generated from [`COMMANDS`].
fn empty_command_hint() -> &'static str {
    static HINT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let mut hint = String::from("commands:");
        for spec in COMMANDS {
            hint.push_str(" :");
            hint.push_str(spec.name);
            hint.push_str(" |");
        }
        hint.truncate(hint.len() - 2);
        hint
    });
    &HINT
}
