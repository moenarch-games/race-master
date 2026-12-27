# How the car drives

Measured in the real simulation by `cargo run --release -p race-master-sim --example handling`, and held
to this table by `crates/race-master-sim/tests/handling.rs`. A change to the car, the tyres or
physics-engine that moves a number further than the last row allows fails the tests until the table is
written anew.

| Surface | Top speed (km/h) | 0 to 100 (s) | 0 to 200 (s) | 200 to 0 (m) | Bend at 80 (m) | at 160 (m) | at 240 (m) | Answer (s) | Slide (°) | Caught in (s) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| tarmac | 298.99 | 2.07 | 5.94 | 66.49 | 18.63 | 55.64 | 84.17 | 0.11 | 4.66 | 0.00 |
| dirt | 294.82 | 2.13 | 6.09 | 79.89 | 31.60 | 96.45 | 142.39 | 0.10 | 18.18 | 0.37 |
| ice | 301.07 | 2.60 | 6.40 | 119.57 | 48.51 | 148.14 | 239.11 | 0.10 | 19.05 | 0.48 |
| may differ by | 5 | 0.1 | 0.2 | 4 | 2 | 4 | 8 | 0.04 | 5 | 0.2 |

- **Bend**: the radius that a held steering key gives at that speed (km/h).
- **Answer**: from pressing the key at 160 km/h until the car turns nine tenths as fast as it will.
- **Slide**: the steepest slide after a dab of the brake in a bend at 140 km/h. **Caught in**: from letting
  go of the key until the car is straight again.

Beyond level road, a boost pad adds 24 m/s² while the car is on it and for 0.35 s after. It takes a car with
both wheels of an axle on it that points and goes along the road to within 8°, and leaves any other alone. Air pushes the car
onto whatever it drives on, by the square of its speed, so that a loop or a wall holds it once it is
fast enough.

## What helps the hands

Everybody has the same help; it is part of the car and of every stored run.

- A held key asks for the slip at which the front tyres hold most, not for an angle of the wheels. Let go,
  the wheels roll free, so a car whose tail stepped out catches itself.
- A swinging tail comes to rest. It is measured against the way the car really goes, so a steady bend or a
  held slide loses nothing.
- Drive and brakes stay near the best slip. Braking and steering at once is what gets the tail loose.
- In the air the car comes level sideways, and steering turns it a little. What the feet do there is the
  driver's own ("In the air").

## In the air

Neither engine nor brakes reach the road, so they fly the car. `crates/race-master-sim/tests/flight.rs`
holds the rule, and `cargo run --release -p race-master-sim --example jumps` prints what each way of doing it
comes to on every jump.

- **The nose.** Hands off, it points where the car flies. The gas holds it 22° above that, the brake 26°
  under it. It nears the angle at 3.5 of the rest a second: from full brake to level takes about a third
  of a second.
- **The flight.** A nose above the way it flies carries the car (up to 3.5 m/s² against a weight of 16 at 234 km/h), one
  under it presses it down. At that speed a leap over the short jump goes 122 m on the gas, 113 m with both
  feet off and 97 m on the brake.
- **The landing.** Within 4° of the road's own angle it costs nothing. Beyond, the car loses of its speed
  what it falls with (square to the road), all of it from 18° on. So a hop costs little whatever one does, and a
  far leap that slaps down flat about 30 km/h.
- **The wheels** turn freely in the air: they come down as fast as the road under them.

## Over the seams

`-- joins` drives over every pair of pieces that can adjoin, on both surfaces, at the speed and on the
line of each of the three machine drivers. The tests want every pair that can be driven at all to be driven
through, without a knock on the body and without a jump of the wheels' load at the join. A pair that no car
can do, such as a far jump straight out of a hairpin, is known from the plan, and the generator does not
lay it.
