/** A saved icon that cannot be displayed, separate from article-loading errors. */
export default class FaviconLoadError extends Error {
  readonly articleUrl: string;
  constructor(articleUrl: string) {
    super(
      "The site icon couldn’t be loaded. Reloading the article will also retry loading its icon."
    );
    this.name = "FaviconLoadError";
    this.articleUrl = articleUrl;
  }
}
