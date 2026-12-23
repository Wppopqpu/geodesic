use crate::{CommandError, Label};

use super::super::{Construction, GeoCommand, ObjectDefinition};

impl Construction {
    /// Applies a command that builds or moves a polygon.
    pub(super) fn apply_polygon(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddFilledPolygon { label, vertices } => {
                self.add_filled_polygon(label, vertices, false)
            }
            GeoCommand::RestoreFilledPolygon { label, vertices } => {
                self.add_filled_polygon(label, vertices, true)
            }
            GeoCommand::AddPolygonArea { label, polygon } => {
                self.require_polygon(&polygon)?;
                self.insert(label, ObjectDefinition::PolygonArea { polygon })
            }
            GeoCommand::AddTranslatedPolygon {
                label,
                polygon,
                dx,
                dy,
            } => {
                if !dx.is_finite() || !dy.is_finite() {
                    return Err(CommandError::InvalidTranslation { label });
                }
                self.require_polygon(&polygon)?;
                self.insert(
                    label,
                    ObjectDefinition::TranslatedPolygon { polygon, dx, dy },
                )
            }
            GeoCommand::AddRegularPolygon {
                label,
                first,
                second,
                sides,
            } => self.add_regular_polygon(label, first, second, sides, false),
            GeoCommand::RestoreRegularPolygon {
                label,
                first,
                second,
                sides,
            } => self.add_regular_polygon(label, first, second, sides, true),
            GeoCommand::AddRegularPolygonVertex {
                label,
                polygon,
                index,
            } => self.add_regular_polygon_vertex(label, polygon, index),
            GeoCommand::TranslateFilledPolygon { label, dx, dy } => {
                self.translate_filled_polygon(label, dx, dy)
            }
            _ => unreachable!("apply_polygon receives only polygon commands"),
        }
    }

    /// Inserts a filled polygon, requiring affine points when it is new and
    /// plain points when it is restored.
    fn add_filled_polygon(
        &mut self,
        label: Label,
        vertices: Vec<Label>,
        restored: bool,
    ) -> Result<(), CommandError> {
        if vertices.len() < 3 {
            return Err(CommandError::TooFewPolygonVertices { label });
        }
        if restored {
            self.require_points(&vertices)?;
        } else {
            self.require_real_affine_points(&vertices)?;
        }
        self.insert(label, ObjectDefinition::FilledPolygon { vertices })
    }

    /// Inserts a regular polygon, requiring affine points when it is new and
    /// plain points when it is restored.
    fn add_regular_polygon(
        &mut self,
        label: Label,
        first: Label,
        second: Label,
        sides: u32,
        restored: bool,
    ) -> Result<(), CommandError> {
        if !(3..=10_000).contains(&sides) {
            return Err(CommandError::InvalidPolygonSides { label });
        }
        if restored {
            self.require_points([&first, &second])?;
        } else {
            self.require_real_affine_points([&first, &second])?;
        }
        self.insert(
            label,
            ObjectDefinition::RegularPolygon {
                first,
                second,
                sides,
            },
        )
    }

    fn add_regular_polygon_vertex(
        &mut self,
        label: Label,
        polygon: Label,
        index: u32,
    ) -> Result<(), CommandError> {
        self.require_regular_polygon_vertex(&polygon, index)?;
        self.insert(
            label,
            ObjectDefinition::RegularPolygonVertex { polygon, index },
        )
    }

    fn require_regular_polygon_vertex(
        &self,
        polygon: &Label,
        index: u32,
    ) -> Result<(), CommandError> {
        match self.definition(polygon) {
            Some(ObjectDefinition::RegularPolygon { sides, .. })
                if (1..=*sides).contains(&index) =>
            {
                Ok(())
            }
            Some(ObjectDefinition::RegularPolygon { .. }) => {
                Err(CommandError::InvalidPolygonVertex {
                    polygon: polygon.clone(),
                    index,
                })
            }
            Some(_) => Err(CommandError::WrongObjectKind {
                label: polygon.clone(),
                expected: "regular polygon",
            }),
            None => Err(CommandError::UnknownLabel {
                label: polygon.clone(),
            }),
        }
    }

    fn translate_filled_polygon(
        &mut self,
        label: Label,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError> {
        let vertices: Vec<&Label> = match self.definitions.get(&label) {
            Some(ObjectDefinition::FilledPolygon { vertices }) => vertices.iter().collect(),
            Some(ObjectDefinition::RegularPolygon { first, second, .. }) => {
                vec![first, second]
            }
            _ => return Err(CommandError::PolygonNotMovable { label }),
        };
        if !dx.is_finite() || !dy.is_finite() {
            return Err(CommandError::PolygonNotMovable { label });
        }
        let mut updates = Vec::with_capacity(vertices.len());
        let mut seen = std::collections::BTreeSet::new();
        for vertex in vertices {
            if !seen.insert(vertex) {
                return Err(CommandError::PolygonNotMovable { label });
            }
            let Some(ObjectDefinition::FreePoint(point)) = self.definitions.get(vertex) else {
                return Err(CommandError::PolygonNotMovable { label });
            };
            let Ok(point) = crate::real_affine_point(*point) else {
                return Err(CommandError::PolygonNotMovable { label });
            };
            let x = point.x + dx;
            let y = point.y + dy;
            if !x.is_finite() || !y.is_finite() {
                return Err(CommandError::PolygonNotMovable { label });
            }
            updates.push((vertex.clone(), crate::ProjectivePoint::real_affine(x, y)));
        }
        for (vertex, point) in updates {
            self.definitions
                .insert(vertex, ObjectDefinition::FreePoint(point));
        }
        Ok(())
    }

    fn require_polygon(&self, polygon: &Label) -> Result<(), CommandError> {
        match self.definitions.get(polygon) {
            Some(
                ObjectDefinition::FilledPolygon { .. }
                | ObjectDefinition::RegularPolygon { .. }
                | ObjectDefinition::TranslatedPolygon { .. },
            ) => Ok(()),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: polygon.clone(),
                expected: "filled polygon",
            }),
            None => Err(CommandError::UnknownLabel {
                label: polygon.clone(),
            }),
        }
    }
}
