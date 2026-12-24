# Xaga motion and progress feedback

While Refresh reloads an article, the button title and screen-reader-only
status report progress. The reload icon rotates when
`prefers-reduced-motion: no-preference` matches. The title and status still
report progress when the icon stays static.
[Toolbar styles](../../../src/components/content/Toolbar.module.css) ·
[Article loading behavior](../../architecture/runtime/article_loading_diagnostics.md)

A progress bar inside the address bar shows that a page is loading. It fills in
one linear motion, or in ten steps unless `prefers-reduced-motion: no-preference`
matches. Its width is an estimate, so it has an accessible name and no value.
[Progress bar styles](../../../src/components/content/ArticleLoadProgress.module.css) ·
[Address bar progress](../../architecture/runtime/article_loading_diagnostics.md#address-bar-progress)

Showing or hiding the Sidebar animates its width and, in the List View header, the
library's buttons, the title, and the collection selector. They share the timing of
`useLayoutMotion`, which gives no transition unless
`prefers-reduced-motion: no-preference` matches.

The title travels between the heading and the selector, taking on the font of the one it
is going to, so that a reader can see that they are the same thing.
[Traveling title](../../../src/components/list/TravelingTitle.tsx)

Put the buttons that share a toolbar capsule in a `ToolbarButtonGroup`. It grows and
shrinks as buttons come and go, and closes when it has none, with the same timing. Give
it conditional children rather than animating a button where it is used.
[Button group](../../../src/components/ToolbarButtonGroup.tsx)

The Inspector drawer, tab indicator, and topic rearrangement follow the
user's motion preference. See [Inspector behavior](../../architecture/interface/article_inspector.md).
