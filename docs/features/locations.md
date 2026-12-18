# Static locations

Choose **+ → Location**, enter a place name and decimal latitude and longitude, then select **Attach pin**. Review, edit or remove it before sending. **Copy coordinates** copies the point. **Open map** sends the coordinates to OpenStreetMap in your browser only after you click. CrabMe does not read your device location.

The picker, draft and messages show an offline local map with a 2 km scale bar and numbered roads where available. Areas without nearby roads use a wider regional view. The scale bar is hidden near the poles where the longitude scale is clamped. The pin marks the point on a generalized map. Open the external map for street detail. No tile server receives coordinates while you read or compose.

Map data is from [Natural Earth](https://www.naturalearthdata.com/about/terms-of-use/) (public domain). To rebuild, download the [GeoJSON files](https://github.com/nvkelso/natural-earth-vector/tree/master/geojson) into `target/`. Strip the `ne_50m_` prefix from `land`, `lakes`, `rivers_lake_centerlines`, `admin_0_boundary_lines_land` and `admin_1_states_provinces_lines`. Replace `ne_10m_` with `detail-` for `roads` and `populated_places_simple`. Keep the `.geojson` extensions. Run `node scripts/build-map.cjs` and copy `target/regions.bin`, `target/roads.bin` and `target/cities.tsv` to `assets/map/`.

## Implementation and limits

A static pin is a validated location on a draft or message, independent of image uploads. The [GroupMe attachment format](https://dev.groupme.com/docs/v3#messages) uses a name and decimal latitude and longitude. Separate group and DM HTTP fixtures cover outbound strings and incoming numbers or strings. Live DM support is unverified. Map URLs are built only from validated numbers and never used for link previews. The [local preview](../../src/ui/map.rs) reads just the visible rows of a bundled, run-length encoded map. Iced caches the widget by coordinates and size. City labels use the same local projection, with longitude wrapping at the date line.

[Back to the guide](../guide.md)
