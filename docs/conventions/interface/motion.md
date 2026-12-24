# Xaga motion and progress feedback

While the library refreshes, the icon of `RefreshLibraryButton` turns when
`prefers-reduced-motion: no-preference` matches. Its circle moves to the middle of
the button to turn there, and the icon completes its turn before it moves back.
The button is disabled and its title reports progress with or without the motion.
[Library refresh button](../../../src/components/RefreshLibraryButton.tsx)

Reloading an article has no motion of its own. The button becomes Stop, and the
address bar shows a progress bar.
[Article loading behavior](../../architecture/runtime/article_loading_diagnostics.md)

A progress bar inside the address bar shows that a page is loading. It fills in
one linear motion, or in ten steps unless `prefers-reduced-motion: no-preference`
matches. Its width is an estimate, so it has an accessible name and no value.
[Progress bar styles](../../../src/components/content/ArticleLoadProgress.module.css) ·
[Address bar progress](../../architecture/runtime/article_loading_diagnostics.md#address-bar-progress)

The Inspector drawer, tab indicator, and topic rearrangement follow the
user's motion preference. See [Inspector behavior](../../architecture/interface/article_inspector.md).
