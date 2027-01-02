# Xaga motion and progress feedback

While something refreshes, the icon of `RefreshButton` turns when
`prefers-reduced-motion: no-preference` matches. Its circle moves to the middle of
the button to turn there, and the icon completes its turn before it moves back.
Set `refreshingColor` to give the icon another color until then. The color does not
depend on motion. `RefreshLibraryButton` uses the accent color, and its title
reports the refresh.
[Refresh button](../../../src/components/controls/RefreshButton.tsx)

Reloading an article has no motion of its own. The button becomes Stop, and the
address bar shows a progress bar.
[Article loading behavior](../../architecture/runtime/article_loading_diagnostics.md)

A progress bar inside the address bar shows that a page is loading. It fills in
one linear motion, or in ten steps unless `prefers-reduced-motion: no-preference`
matches. Its width is an estimate, so it has an accessible name and no value.
[Progress bar styles](../../../src/components/content/ArticleLoadProgress.module.css) ·
[Address bar progress](../../architecture/runtime/article_loading_diagnostics.md#address-bar-progress)

Background work shows as text at the bottom of the Sidebar. A progress bar below the
text shows only when `prefers-reduced-motion: no-preference` matches. The status appears
and disappears without motion.
[Sidebar progress](../../../src/components/sidebar/SidebarProgress.module.css)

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

Rows in the Sidebar's sections glide to their new places when a list rearranges, unless
the user prefers reduced motion. Favorites and their folder headings use `useRowMotion`.
The virtual lists use `useRowRearrangement`, with the same timing.
[Favorites rows](../../../src/components/sidebar/useRowMotion.ts) ·
[Virtual rows](../../../src/components/sidebar/useRowRearrangement.ts)

An article that its context menu marks as read under Unread fades and closes before it
leaves the list, after it has shown its new state. With reduced motion, it leaves without
the animation. [List rows](../../../src/components/list/EntityList.module.css)

The Inspector's panel slides beside the article with the timing of `useLayoutMotion`. The
article takes its final width in one step when the motion starts, because animating the
width would lay out the article on every frame.
[Panel styles](../../../src/components/content/EntityView.module.css)

The article's drawer slides in and out with the timing of `useLayoutMotion`. In a narrow
window it moves with a transform, which stays smooth while the article loads.
[Article drawer](../../../src/hooks/useSlideArticle.ts)

The Inspector drawer, tab indicator, and topic rearrangement follow the
user's motion preference. See [Inspector behavior](../../architecture/interface/article_inspector.md).
