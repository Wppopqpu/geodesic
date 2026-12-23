(geodesic 6
  (point A -1 -0.5)
  (point B 1 0.5)
  (segment s A B)
  (point P -0.5 1)
  (perpendicular_foot F P s)
  (segment drop P F)
  (hide A) (hide B))
