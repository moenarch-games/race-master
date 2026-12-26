# Split-screen time trials

The browser host loads two to four same-origin clients on a common scenario. Each client owns a separate simulation and camera. This preserves existing gameplay and replay rules at the cost of running a renderer per client. Only the host chooses a scenario, releases all clocks and compares terminal times. Native play is unchanged.

The browser modules come from the multiplayer-setup-service source archive in `scripts/build-web.sh`. Update the revision and checksum together. The game adapter in `web/split.ts` defines the scenario parameters, button mapping and how to read an outcome. Never pass automation parameters into the competition. Keep solo actions that change the scenario out of the embedded views.

The browser check exercises separate keys for the first two clients. Additional seats require phones and use the same actions. A round locks its size until restart. The controller's upstream tests exercise real WebRTC pairing, input isolation and disconnects. Check both phones on the same Wi-Fi before claiming device compatibility.
