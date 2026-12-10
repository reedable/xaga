# Xaga motion and progress feedback

While Refresh reloads an article, the button title and screen-reader-only
status report progress. The reload icon rotates when
`prefers-reduced-motion: no-preference` matches. The title and status still
report progress when the icon stays static.
[Toolbar styles](../../../src/components/content/Toolbar.module.css) ·
[Article loading behavior](../../architecture/runtime/article_loading_diagnostics.md)

The Inspector drawer, tab indicator, and topic rearrangement follow the
user's motion preference. See [Inspector behavior](../../architecture/interface/article_inspector.md).
