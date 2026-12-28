# lib/svg -- SVG reader and rasteriser

Purpose: turns SVG octets into pixels. Also the shared SVG building blocks of Certus, whose own painter
(`lib/svg/paint.fi` there) imports them.

| module | what it does |
|---|---|
| svgxml | XML reader and node tree |
| svgnames | element name hashes, word comparison |
| svgsheet | `style` attribute, `<style>` element, cascade |
| svgview | viewBox, preserveAspectRatio, viewport matrix |
| svgref | lookup by `id`, ancestor test |
| svglength | lengths with units and percentages |
| svggradient, svggradread | gradient value and colour; reading the gradient elements |
| svgshape | rect, circle, ellipse, line, polyline and path as outlines |
| color, matrix, path, dash | paint values, transforms, path data, stroking |
| fontsel | font choice of SVG text |
| paint | tree walk and painter |
| svgimage, svg_main | image entry point for the toolkit, command line tool |

Tests: tools/fui/svgmodules_main.fi (tools/fui/run.sh).
