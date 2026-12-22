(geodesic 10
  (point O -0.6 0)
  (point A -0.3 0)
  (point B 0.2 0)
  (point P -0.3 0.3)
  (transformed Q P (dilate O A B))
  (segment first O P)
  (segment second O Q))
