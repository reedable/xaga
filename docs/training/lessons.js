// Curriculum content. Paths are relative to training/index.html.
const TRAINING = {
  product: {
    title: "Product owner / UX designer",
    description:
      "Understand Xaga’s purpose, domain, workflows, and product trade-offs.",
    lessons: [
      {
        id: "purpose",
        level: "Introduction",
        title: "From discovery to insight",
        objective: "Explain what Xaga is designed to help its user achieve.",
        paragraphs: [
          "Xaga is a personal knowledge management tool. It helps you save material worth reading, connect it to what you already know, and develop your own insights.",
          "When deciding what to build, ask how it will help the user learn. Receiving more articles or opening them faster can be useful, but neither tells you whether the user has gained a better understanding of the subject.",
          "The user does the thinking. Xaga helps them work with material, but they decide which claims to accept and what conclusions to draw.",
        ],
        example:
          "You propose a badge for “most articles opened today.” Before choosing that measure of success, ask whether opening more articles helps the user understand or connect them.",
        questions: [
          {
            prompt: "Which outcome best matches Xaga’s stated purpose?",
            answers: [
              {
                text: "A user connects an article to prior knowledge and develops an insight.",
                feedback:
                  "Reading, connecting ideas, and developing understanding are the outcomes described in Xaga’s README.",
                correct: true,
              },
              {
                text: "The user receives every article before anyone else.",
                feedback:
                  "Being first to receive an article does not establish that the user understands it.",
                correct: false,
              },
              {
                text: "Xaga guarantees that every saved article is true.",
                feedback:
                  "Xaga protects the handling of content; it cannot guarantee the truth of every article.",
                correct: false,
              },
            ],
          },
          {
            prompt: "Does saving an article in Xaga mean its claims are true?",
            answers: [
              {
                text: "No. The user still needs to judge the article’s claims.",
                feedback:
                  "Xaga helps you work with material. Saving an article does not verify its claims or decide what you should believe.",
                correct: true,
              },
              {
                text: "Yes. Saving the article means its arguments have been fact-checked.",
                feedback:
                  "Saving an article does not fact-check it. Judging its arguments remains the user’s responsibility.",
                correct: false,
              },
              {
                text: "Yes, if the article is popular.",
                feedback:
                  "Popularity does not establish whether a claim is true. The user still needs to assess it.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Product purpose",
            path: "../../README.md",
          },
          {
            title: "Secure defaults and user-controllable trade-offs",
            path: "../architecture/security/fetching_remote_content.md#user-controllable-trade-offs",
          },
        ],
      },
      {
        id: "collections",
        level: "Introduction",
        title: "Browse by feed, Topic, or website",
        objective:
          "Distinguish the source of an article, a Topic, and browsing by website.",
        paragraphs: [
          "A Feed brings articles into your library. A Topic finds material related to a subject. You add Feeds and create Topics; each has its own saved record.",
          "When you create a Topic, Xaga may show similar Topics from the search index. You can open a match, revise your draft, or create a separate Topic. A Topic can be missing from the suggestions while indexing is pending. If the check is unavailable, you can still choose Create Anyway.",
          "A website can publish several feeds. Suppose example.com publishes one feed called “Arts” and another called “Entertainment”. A user can subscribe to either feed or both. Each Feed shows its own articles. Choosing example.com in Xaga’s Sites section brings together the saved articles from that website, regardless of which feed supplied them.",
          "These are different ways to browse the same library. Use a Feed to follow a particular subscription, a Topic to group related material, or the Sites section to browse by website. Xaga groups articles using their web addresses. This shows articles already in the library; it does not fetch every article on the website or subscribe the user to its other feeds.",
        ],
        example:
          "You subscribe to two feeds from example.com: “Arts” and “Entertainment”. Open “Arts” to browse articles from that feed, or “Entertainment” to browse articles from the other. Choose example.com in Sites to see the saved articles from both together.",
        questions: [
          {
            prompt:
              "You subscribe to two feeds from example.com: one called “Arts” and another called “Entertainment”. When you choose example.com in Xaga’s Sites section, which articles should appear?",
            answers: [
              {
                text: "Saved articles from example.com, regardless of which feed supplied them.",
                feedback:
                  "The Sites section groups articles already in the library by website, so it can bring together articles from several feeds.",
                correct: true,
              },
              {
                text: "Only articles from whichever feed you added first.",
                feedback:
                  "The feed’s subscription order does not affect this list. Saved articles from either feed can appear when their web addresses belong to example.com.",
                correct: false,
              },
              {
                text: "No articles until you manually add them to a group for example.com.",
                feedback:
                  "Xaga groups saved articles by their web addresses automatically. You do not add them to this list manually.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "You save your first article from example.com. Must you create a group for example.com before it appears in Xaga’s Sites section?",
            answers: [
              {
                text: "No. Xaga lists example.com automatically using the article’s web address.",
                feedback:
                  "The Sites section is populated from saved articles. Unlike a Topic, a group of articles from one website does not need to be created separately.",
                correct: true,
              },
              {
                text: "Yes. You must create and name the group yourself.",
                feedback:
                  "Xaga gets the website name from the article’s address and groups its saved articles automatically.",
                correct: false,
              },
              {
                text: "Yes. You must subscribe to a feed from that website first.",
                feedback:
                  "Browsing saved articles by website does not require subscribing to a feed from that website.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Organization model",
            path: "../architecture/library/organization_model.md",
          },
          {
            title: "How articles are grouped by website",
            path: "../architecture/library/sites.md",
          },
          {
            title: "Domain types",
            path: "../../src/domain.ts",
          },
        ],
      },
      {
        id: "markings-and-saved",
        level: "Introduction",
        title: "Read status, bookmarks, and tags",
        objective:
          "Distinguish read status, bookmark color, and tags, and tell which articles are Saved.",
        paragraphs: [
          "Read status, bookmarks, and tags answer different questions about an article. Read or unread records read status. A bookmark marks a whole article or stored PDF with a color. Tags are labels you choose to organize it.",
          "Bookmark colors are Red, Orange, Yellow, Green, Blue, and Violet. Changing the color keeps the article bookmarked; deleting the bookmark takes its color away. Xaga uses the color itself to record the bookmark rather than saving an extra yes/no value.",
          "Articles and annotations can each have several tags. Open a highlighted passage’s Annotation details and select Tags to assign labels directly to that annotation. Its parent and siblings keep their own assignments. Removing Research from one target leaves the Research tag available elsewhere. An article or PDF is Saved when it has at least one of these: a bookmark color, a tag, a comment, or an annotation. Removing one leaves it Saved while it has another. Read status does not count. Annotations also appear as separate results when they belong to the current list.",
          "In Find or create a tag, Return and Command-Return do different things. Return assigns a tag you already have: the one with exactly the name you typed, or the only one that contains it. If several tags match and none is exact, Return does nothing. Command-Return creates a tag with the name you typed and assigns it. If that name already exists, it assigns the existing tag. Return never creates a tag, so a typing mistake cannot add one by accident, and neither key removes a tag. To rename or delete a tag everywhere, right-click it in the Inspector or the sidebar and choose Edit Tag…. Show Tags in Sidebar, below the tags, takes you there.",
        ],
        example:
          "Suppose you have tags named js and json. Typing jso and pressing Return assigns json, the only match. Typing js and pressing Return assigns js, the exact match. Typing j matches both, so Return does nothing. To make a new tag named jso, type it and press Command-Return. An unread article can be bookmarked Violet and have a tag named Research at the same time. In Tags browsing, each article or annotation must directly have every selected tag; assignments split across targets do not combine. Marking it as read should remove neither the bookmark nor the tag.",
        questions: [
          {
            prompt:
              "An unread article has a Blue bookmark and a comment, and no tags or annotations. You delete the bookmark. Is the article still Saved?",
            answers: [
              {
                text: "Yes. Its comment keeps it Saved.",
                feedback:
                  "A color, a tag, a comment, or an annotation is each enough on its own.",
                correct: true,
              },
              {
                text: "No. Only a bookmark color makes an article Saved.",
                feedback:
                  "A bookmark is one of four reasons. A tag, a comment, or an annotation also makes an article Saved.",
                correct: false,
              },
              {
                text: "Yes, but only until you mark it as read.",
                feedback:
                  "Read status is independent of Saved. The comment keeps the article Saved either way.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "An article has a tag named “Research”. You remove that tag from this article. What should happen?",
            answers: [
              {
                text: "This article loses the Research tag. The tag remains available elsewhere.",
                feedback:
                  "Removing a tag from one article does not delete the tag or the article. Other articles keep their tags.",
                correct: true,
              },
              {
                text: "Every article loses the Research tag.",
                feedback:
                  "You removed the tag from only this article. Deleting the tag everywhere is a separate action that requires confirmation.",
                correct: false,
              },
              {
                text: "This article loses both the Research tag and its bookmark.",
                feedback:
                  "Removing a tag does not change whether the article is bookmarked.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Saved",
            path: "../architecture/library/organization_model.md#saved",
          },
          {
            title: "Read status, bookmarks, and color",
            path: "../architecture/library/organization_model.md#reading-state-bookmarks-and-color",
          },
          {
            title: "Tags",
            path: "../architecture/library/organization_model.md#tags",
          },
          {
            title: "Return and Command-Return in the tag field",
            path: "../architecture/library/tags.md#entry-assignment-api",
          },
          {
            title: "Bookmark commands",
            path: "../../src-tauri/src/commands/bookmarks.rs",
          },
        ],
      },
      {
        id: "accessibility",
        level: "Introduction",
        title: "Accessibility is a product requirement",
        objective:
          "Include keyboard access, screen-reader feedback, and readable presentation in feature acceptance.",
        paragraphs: [
          "Xaga treats accessibility as a requirement of the product. A feature needs to work for people who navigate with a keyboard, use a screen reader, or need readable contrast. These are part of deciding whether the feature is complete.",
          "The Inspector provides a concrete example. Its drawer needs an accessible name, keyboard access to its controls, Escape to close, and focus kept inside while open. Closing returns focus to the control that opened it, with the reading pane as a fallback. This lets someone use the feature without a mouse and continue where they left off.",
          "A control’s status must be understandable without relying on one visual cue. Xaga’s tag buttons expose whether they are selected through `aria-pressed`, which screen readers can announce. Reload provides status text even when its animation is disabled. Include these behaviors in the feature’s design and acceptance criteria, then verify them rather than assuming the component library supplies them.",
        ],
        example:
          "A tag button changes color when selected, but does not expose that selection to a screen reader. The visible toggle works, yet the feature still needs its accessible selected state implemented and checked.",
        questions: [
          {
            prompt:
              "New tag controls work with a mouse, but their buttons cannot be reached with the keyboard. Is the feature complete?",
            answers: [
              {
                text: "No. Keyboard access is part of the feature’s requirements.",
                feedback:
                  "Xaga treats accessibility as required behavior, not an optional later enhancement.",
                correct: true,
              },
              {
                text: "Yes. Keyboard support can always be left for a later improvement.",
                feedback:
                  "Deferring keyboard support leaves a required way of using the feature unavailable.",
                correct: false,
              },
              {
                text: "Yes, if the buttons have readable labels.",
                feedback:
                  "Readable labels help, but do not make unreachable controls usable from the keyboard.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A selected tag button changes color. What else should communicate its selected state to a screen reader?",
            answers: [
              {
                text: "Expose the state through `aria-pressed`.",
                feedback:
                  "Xaga’s tag buttons use aria-pressed so selection is available to assistive technology as well as visible on screen.",
                correct: true,
              },
              {
                text: "A stronger color change alone.",
                feedback:
                  "Color alone does not expose the selected state to a screen reader.",
                correct: false,
              },
              {
                text: "An animation when the tag is selected.",
                feedback:
                  "Motion does not replace accessible state and must not be the only cue.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Product accessibility commitment",
            path: "../../README.md#accessibility",
          },
          {
            title: "Inspector keyboard and focus behavior",
            path: "../architecture/interface/article_inspector.md#responsive-presentation-and-keyboard-access",
          },
          {
            title: "Tag button selected states",
            path: "../architecture/library/tags.md#entry-assignment-api",
          },
          {
            title: "Motion and static feedback",
            path: "../conventions/interface/motion.md",
          },
        ],
      },
      {
        id: "context",
        level: "Applied",
        title: "Keep your place while reading",
        objective:
          "Recognize when the list changes and when only an article’s details change.",
        paragraphs: [
          "When you are looking at unread articles and open one, Xaga marks it as read. It changes how the article appears but leaves it in the list. You can see what you just opened and continue without losing your place.",
          "The same rule applies to bookmark changes. Deleting an article's bookmark in an open Saved list does not immediately remove the article from that list. Choosing another list or changing a filter asks for a fresh set of matching articles.",
          "Marking from an article's menu is different, because it says that you are done with the article. With Unread chosen, Mark as Read and Mark This and Above as Read show the change for a moment, and then the articles leave the list.",
          "The sidebar keeps its place too. Its counts change as you read, but collections do not move, disappear, or appear until you change the filter. A collection with nothing left to read stays where it is, without a number.",
          "Removing a favorite also leaves its current list and open article in place. A favorite is a way to reach content, not the content itself. Deleting an article or collection is a different operation; this rule does not specify deletion behavior.",
        ],
        example:
          "Look at your unread articles and open the first one. It stays in the list after being marked read. If you later reopen the unread list, Xaga can show a new list that excludes articles you have read.",
        questions: [
          {
            prompt:
              "You’re looking at your unread articles and open one to read it. Xaga marks it as read. Should it disappear from the list, or stay visible?",
            answers: [
              {
                text: "Keep the article in the list and show that it has been read.",
                feedback:
                  "The article stays visible until you ask for a fresh list, for example by changing the filter or opening another list.",
                correct: true,
              },
              {
                text: "Remove the article from the list immediately.",
                feedback:
                  "Removing it immediately would make you lose your place while reading.",
                correct: false,
              },
              {
                text: "Keep showing the article as unread until Xaga restarts.",
                feedback: "The article should show that it has been read.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "You open a Topic through a favorite, then remove that favorite. What should happen?",
            answers: [
              {
                text: "The favorite disappears, but you can keep reading the Topic’s articles.",
                feedback:
                  "Removing a favorite does not close what you opened through it.",
                correct: true,
              },
              {
                text: "The articles are removed from the Topic.",
                feedback:
                  "A favorite does not decide which articles belong to a Topic.",
                correct: false,
              },
              {
                text: "The open article closes.",
                feedback:
                  "Removing the favorite preserves the open list and article.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "ListView behavior",
            path: "../architecture/interface/list_view.md",
          },
          {
            title: "When the sidebar sorts and hides",
            path: "../architecture/library/favorites.md#collection-filter",
          },
          {
            title: "Navigation state",
            path: "../../src/hooks/useRouter.tsx",
          },
        ],
      },
      {
        id: "favorites",
        level: "Applied",
        title: "Favorites point to saved material",
        objective:
          "Explain what a favorite saves and what happens when its destination is unavailable.",
        paragraphs: [
          "A favorite can open an article, Feed, Topic, Tag, or the list of saved articles from a website. A Tag favorite opens Tags browsing with only that tag selected. Deleting the tag leaves its favorite as an unavailable favorite until the user removes it, and merging two tags keeps one favorite. A favorite points to existing content rather than making a copy. The library stores these references in `favorites.yaml`.",
          "A Smart Folder is also listed under Favorites. It saves criteria and lists whatever currently matches them. Deleting a Smart Folder deletes its criteria and favorite, and keeps the matching articles and annotations.",
          "When adding a favorite, choose the top level or an existing folder. A collection edit form shows the favorite’s current location. Saving a different location moves the favorite, and choosing No Favorite removes it.",
          "A Favorites folder is a collection too. Clicking its name lists the items of everything in it, each once and newest first, and clicking its arrow expands or collapses it. Its number counts each article once, so it can be smaller than the sum of the numbers inside it.",
          "Favorites folders can have the same title in different locations. When an edit would create a duplicate folder path, Xaga shows the conflicting path and leaves the tree as it was. Existing duplicates stay visible so the user can resolve them.",
          "If Xaga cannot read a favorite’s destination, it keeps the favorite and offers Retry and Remove from Favorites. A failed read does not establish that the content was deleted. Keeping the favorite lets it work again if the content becomes available.",
          "A favorite to example.com can still open an empty article list after all saved articles from that website are removed. That is different from an unreadable Topic. In a read-only library, viewing is allowed but saved changes are refused: you can open favorites and retry unavailable ones, but cannot remove a favorite.",
        ],
        example:
          "A Topic cannot be read temporarily. Its favorite stays visible. Retry tries to find the same Topic again; Remove from Favorites removes only that route to it.",
        questions: [
          {
            prompt:
              "A Topic favorite is still saved, but Xaga cannot currently read the Topic. What should the interface offer?",
            answers: [
              {
                text: "Keep the favorite, with Retry and Remove from Favorites actions.",
                feedback:
                  "The Topic may become readable again. A failed read is not proof that it was deleted.",
                correct: true,
              },
              {
                text: "Automatically remove the favorite.",
                feedback:
                  "That would discard something the user saved, even if the Topic is only temporarily unavailable.",
                correct: false,
              },
              {
                text: "Create a new Topic with the same title.",
                feedback:
                  "A new Topic would not restore the original Topic and its contents.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "You added a favorite to the saved articles from example.com. No articles from that website remain in the library. What should the favorite do?",
            answers: [
              {
                text: "Open an empty article list for example.com, with zero counts.",
                feedback:
                  "The favorite identifies the website. An empty list is still valid even when no saved articles match it.",
                correct: true,
              },
              {
                text: "The favorite becomes permanently broken.",
                feedback:
                  "The website’s article list can be empty without being broken. New saved articles from example.com can appear there later.",
                correct: false,
              },
              {
                text: "Delete a separate file containing the website’s article list.",
                feedback:
                  "Xaga calculates the list from saved article addresses. There is no separate membership file to delete.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Pin storage rules",
            path: "../architecture/library/favorites.md",
          },
          {
            title: "Favorites for websites",
            path: "../architecture/library/sites.md#favorites",
          },
          {
            title: "Resolving favorite destinations",
            path: "../../src/hooks/useResolvedFavorites.ts",
          },
        ],
      },
      {
        id: "tags",
        level: "Applied",
        title: "Renaming and merging tags",
        objective: "Explain what renaming, merging, and deleting a tag change.",
        paragraphs: [
          "A tag has a name and a permanent ID. Renaming it changes the name while keeping it the same tag. Xaga ignores spaces at the start or end and compares names in lowercase. Research and RESEARCH match; straße and strasse remain different because lowercase conversion does not turn ß into ss.",
          "If you try to rename Research to Notes and Notes already exists, Xaga asks separately whether to merge them. A merge combines their assignments under the name Notes. It loses the distinction between articles that previously had Research, Notes, or both, so the confirmation must explain that this cannot be undone.",
          "Removing a tag from one article, deleting a tag everywhere, and deleting an article are separate actions. Global tag deletion removes article and annotation assignments but keeps the articles and annotations. Renames, merges, and deletions save progress so they can resume after interruption. They use indexed article and annotation assignments to find parent files; a file missed by that index can later cause an old tag name to reappear as a separate tag.",
        ],
        example:
          "You try to rename Research to Notes, but Notes already exists. Xaga should ask whether to merge them and explain the consequences. It must not silently merge them as part of the rename.",
        questions: [
          {
            prompt: "Which two tag names does Xaga treat as the same name?",
            answers: [
              {
                text: "Research and RESEARCH.",
                feedback:
                  "Xaga ignores letter case when comparing names but keeps the display spelling.",
                correct: true,
              },
              {
                text: "straße and strasse.",
                feedback:
                  "Converting letters to lowercase does not change ß to ss.",
                correct: false,
              },
              {
                text: "Any two names that look alike.",
                feedback:
                  "The comparison uses specified text rules, not visual similarity.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "You rename Research to Notes, but a tag named Notes already exists. What should Xaga do?",
            answers: [
              {
                text: "Ask separately whether to merge the tags and explain that their original assignments cannot be restored.",
                feedback:
                  "Merging changes which tags articles have and cannot be silently treated as a rename.",
                correct: true,
              },
              {
                text: "Merge the tags immediately without asking.",
                feedback:
                  "The requested name does not authorize an irreversible merge.",
                correct: false,
              },
              {
                text: "Delete the articles with the Research tag.",
                feedback: "Tag operations do not delete articles.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Tag naming and transitions",
            path: "../architecture/library/organization_model.md#tags",
          },
          {
            title: "Tag storage",
            path: "../architecture/library/tags.md",
          },
          {
            title: "Registry implementation",
            path: "../../crates/xaga-core/src/tags.rs",
          },
        ],
      },
      {
        id: "moving-articles",
        level: "Applied",
        title: "Move articles to another library",
        objective:
          "Tell which articles an export includes and what does not arrive with them.",
        paragraphs: [
          "Xaga moves articles between libraries with a bookmarks file, the format that web browsers use. File → Export Saved Articles… includes every Saved article and stored PDF: those with a bookmark color, a tag, a comment, or an annotation. Export Articles…, in a tag’s menu, includes only the articles that have that tag themselves. A tag on an annotation does not count. Neither export includes articles in Trash.",
          "For each article, the file holds the address, title, summary, dates, bookmark color, and all of its tags. It does not hold comments, annotations, or an annotation’s tags. It holds links rather than article text, images, or PDF files, so the other library loads each article from its website.",
          "File → Import Bookmarks… adds the articles to the open library and lists them under Imported. Clear All Imported… takes them out of that list, and they stay in the library. An article that was Saved only for its comment or annotation arrives without it, so it is not Saved there and a later export of Saved articles leaves it out. The same is true of articles from another app that arrive without a tag or color. A comma separates tags in the file, so a tag named “Smith, J” arrives as “Smith” and “J”.",
        ],
        example:
          "You export the Saved articles of a library that has three: one with a Green bookmark, one with a tag named Research, and one with only a comment. All three arrive under Imported in the other library. The first two are Saved there. The third is not, because its comment stayed behind.",
        questions: [
          {
            prompt:
              "An article has no bookmark, tags, or comment, but one of its annotations has the tag Research. Which export includes the article?",
            answers: [
              {
                text: "Export Saved Articles…, but not exporting the Research tag.",
                feedback:
                  "The annotation makes the article Saved. Exporting a tag includes only articles that have the tag themselves.",
                correct: true,
              },
              {
                text: "Both exports.",
                feedback:
                  "The tag belongs to the annotation, not the article, so exporting Research leaves the article out.",
                correct: false,
              },
              {
                text: "Neither export, because the article has no bookmark.",
                feedback:
                  "A bookmark is only one of the four reasons an article is Saved. An annotation is enough.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "An article is Saved only because it has a comment. You export the Saved articles and import the file into an empty library. What do you find there?",
            answers: [
              {
                text: "The article is under Imported, without its comment, and is not Saved.",
                feedback:
                  "The file does not carry comments. Tag, bookmark, comment on, or annotate the article to make it Saved there.",
                correct: true,
              },
              {
                text: "The article is Saved, with its comment.",
                feedback:
                  "The file holds the article’s address, title, summary, dates, color, and tags, but not its comment.",
                correct: false,
              },
              {
                text: "The article is missing, because the export left it out.",
                feedback:
                  "The export includes every Saved article, and a comment makes an article Saved. Only the comment stays behind.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Move articles to another library",
            path: "../user_guide.md#move-articles-to-another-library",
          },
          {
            title: "Saved",
            path: "../architecture/library/organization_model.md#saved",
          },
          {
            title: "Tags in bookmark files",
            path: "../architecture/library/tags.md#tags-in-bookmark-files",
          },
          {
            title: "Bookmark file format",
            path: "../../crates/xaga-core/src/persistence/bookmarks.rs",
          },
        ],
      },
      {
        id: "capabilities",
        level: "Applied",
        title: "Read-only mode is different from unavailable search",
        objective:
          "Distinguish an inability to save changes from an inability to use semantic features.",
        paragraphs: [
          "A read-only library lets you view existing data but refuses saved changes. This can happen because another process holds the library’s write lock or because the stored library version cannot be used for writing by this version of Xaga. Opening the library does not automatically upgrade it.",
          "Semantic search finds material by meaning. It uses an embedding model, which turns content into numerical representations, together with an embedding database. Related items and the Topic sort Most Relevant also use the model and database.",
          "Write access and semantic features can succeed or fail independently. Semantic search can work in a read-only library. A model failure can disable semantic search while ordinary library changes remain possible. While an installed model initializes at launch, the main window waits. A missing model leaves browsing available during the confirmed download and setup workflow. In a writable library, the user can decline by turning indexing off for that library. The user can also change the preference in Settings. If initialization fails, browsing remains available with the affected features disabled. If restarting does not help, the user can rebuild the index from the library files in Settings → General.",
        ],
        example:
          "The embedding model fails verification, but Xaga still has permission to write to the library. Ordinary reading and editing remain available; semantic search and Related do not.",
        questions: [
          {
            prompt: "Can semantic search work while a library is read-only?",
            answers: [
              {
                text: "Yes, if the existing embedding database and model are ready.",
                feedback:
                  "Searching existing data does not require permission to change the library.",
                correct: true,
              },
              {
                text: "No. Every search needs permission to write to the library.",
                feedback:
                  "Read-only Xaga processes can initialize a model and database for queries.",
                correct: false,
              },
              {
                text: "Only if opening the library automatically upgrades it.",
                feedback:
                  "Opening a library does not automatically upgrade it.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "The model fails verification, but Xaga still has permission to change the library. What should remain possible?",
            answers: [
              {
                text: "Ordinary library changes, while semantic search and related features are unavailable.",
                feedback:
                  "Model failure does not remove permission to write to the library.",
                correct: true,
              },
              {
                text: "Nothing can be changed because model failure makes the library read-only.",
                feedback:
                  "Library mode depends on whether Xaga holds its writer, not whether the model is ready.",
                correct: false,
              },
              {
                text: "Nothing can open until model loading succeeds.",
                feedback:
                  "An initialization failure allows the main window to open with the affected features unavailable.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Embedding startup and runtime capability",
            path: "../architecture/security/embedding_model_trust.md#installed-checksum-failure",
          },
          {
            title: "Library opening",
            path: "../architecture/library/library_version.md#runtime-opening",
          },
          {
            title: "Startup provider",
            path: "../../src/providers/EmbeddingStartupProvider.tsx",
          },
        ],
      },
      {
        id: "article-refresh",
        level: "Applied",
        title: "Refreshing an externally edited article",
        objective:
          "Explain what happens to external body edits, annotations, and tags when you refresh an article.",
        paragraphs: [
          "You can edit a saved article’s Markdown file in a text editor outside Xaga. If you then choose “Reload this page” in the article toolbar, Xaga replaces the body with a new copy from the website. Your body edits are lost, including added text, changed links, and inserted images.",
          "Annotations and tags you add in Xaga are preserved. To retain external body edits too, keep a separate copy before refreshing; Xaga does not merge them into the new body.",
          "This is article refresh. Feed refresh checks subscriptions for articles.",
        ],
        example:
          "You edit an article’s body outside Xaga and add an annotation and tag in Xaga. After article refresh, the annotation and tag remain, but your body edits are gone.",
        questions: [
          {
            prompt:
              "You edit an article’s Markdown body outside Xaga and add an annotation and tag in Xaga. After a successful article “Reload this page”, what remains?",
            answers: [
              {
                text: "The annotation and tag remain; the external body edits are lost.",
                feedback:
                  "Reload this page replaces the body without merging external edits. Annotations and tags are preserved.",
                correct: true,
              },
              {
                text: "The annotation, tag, and external body edits all remain.",
                feedback:
                  "Reload this page preserves annotations and tags, but replaces the body, losing external edits.",
                correct: false,
              },
              {
                text: "Only the new body remains; the annotation and tag are removed.",
                feedback:
                  "Replacing the body does not remove annotations or tags.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "You edited an article’s body outside Xaga. You want to refresh it from the website and keep your edits for later. What should you do?",
            answers: [
              {
                text: "Keep a separate copy of your edits, then use the article’s “Reload this page”.",
                feedback:
                  "The separate copy retains your edits when refresh replaces the body.",
                correct: true,
              },
              {
                text: "Use the article’s “Reload this page” and rely on Xaga to merge your edits.",
                feedback:
                  "Reload this page replaces the body; it does not merge external edits.",
                correct: false,
              },
              {
                text: "Refresh the feeds to replace the body and retain your edits.",
                feedback:
                  "Feed refresh checks subscriptions. It does not replace this article’s body.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Manual edits and article refresh",
            path: "../architecture/security/handling_persisted_content.md#manual-edits-and-article-refresh",
          },
          {
            title: "Article refresh control",
            path: "../../src/components/content/Toolbar.tsx",
          },
        ],
      },
      {
        id: "privacy",
        level: "Advanced",
        title: "A speed improvement can change privacy",
        objective:
          "Assess how a loading or performance change could let websites track the user.",
        paragraphs: [
          "Xaga’s secure-default rule is to start with secure settings. If a website needs a less secure option to work, the user must control that choice and understand its consequences. A loading failure must not silently relax the settings.",
          "In Settings → Privacy, Send referring URLs for feed redirects and Allow compressed feed transfers are off by default. The first discloses the previous feed URL to redirect destinations; the second advertises gzip support in exchange for potentially smaller transfers. Both apply to the next feed add, refresh, or import, not article-loader headers. Keep website sessions retains cookies and site data for listed websites when a new loader window opens. Removing a website from the list deletes its saved data.",
          "Summary shows saved content and is the default until you choose Reader. Reader can load the publisher page when Xaga has no saved article body. In Settings → Privacy, Load remote images lets WebKit request images, which can reveal visits to image hosts. Save article images for offline viewing needs both image switches on and can make additional requests for missing images and site icons. Xaga displays images already in your library without requesting them again. If you enable publisher JavaScript, scripts can still request image data with remote images off. On macOS, Allow IndexedDB is off by default. Turning it on lets scripts store data for a site in new loaders. If you keep the website session, saved identifiers can link visits. Storing a WebCrypto key can produce a macOS keychain prompt.",
          "Settings → Security exposes Allow unencrypted HTTP, Allow HTTPS connections on other ports, and Maximum redirects. Read each consequence before changing it: HTTP permits traffic that can be read or changed in transit, extra CONNECT ports broaden reachable services, and additional redirects follow more website-selected destinations. Proxy controls apply to new proxy requests or tunnels, while the redirect cap applies to the next feed operation and to the first page load of the next article. These controls do not establish complete WebKit isolation. General groups size limits and timeouts; Appearance’s Reading subsection chooses the global Default article view. A Feed can set its own default for articles opened from it. The selector to the left of Reload this page in the article toolbar changes the current article’s presentation.",
          "Faster loading can come at a privacy cost. A website can recognize later requests if Xaga keeps cookies, connections, or other values the website supplied. One example is an ETag: a server-provided cache value that Xaga’s HTTP client sends back to check whether content changed. A unique ETag can identify that client and help the website link the user’s visits.",
          "Xaga limits retained state by creating HTTP clients for fetching feeds for each command and limiting the lifetime of article-loading webviews, its embedded browser windows. Reusing these resources needs a privacy review. Security claims also need evidence: native tests show cases where WebKit reaches loopback addresses on the user’s machine without using the configured proxy. The proxy therefore does not establish complete network isolation.",
        ],
        example:
          "Keeping an article-loading browser window alive may save startup time. Before accepting that change, identify which website-provided data would survive and whether a website could use it to recognize later visits.",
        questions: [
          {
            prompt:
              "A proposal would keep ETag values between feed fetches to avoid downloading unchanged content. How should that change be reviewed?",
            answers: [
              {
                text: "As a performance and privacy trade-off requiring an explicit decision.",
                feedback:
                  "A website can give Xaga’s HTTP client a unique ETag and recognize it when the same value returns on a later request.",
                correct: true,
              },
              {
                text: "As a speed improvement with no effect on privacy.",
                feedback:
                  "Keeping website-provided data between requests can let a website recognize the user.",
                correct: false,
              },
              {
                text: "As proof that the privacy defaults are defective.",
                feedback:
                  "The loading cost must be weighed against privacy; it does not justify changing the default silently.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "Native tests show that some WebKit requests bypass the configured proxy. Which statement is accurate?",
            answers: [
              {
                text: "The proxy checks requests that reach it, but does not prove all WebKit traffic is contained.",
                feedback:
                  "A proxy cannot check a request that bypasses it. The observed bypasses limit the security claim.",
                correct: true,
              },
              {
                text: "The proxy’s checks prove that every WebKit request is restricted.",
                feedback:
                  "The native tests demonstrate exceptions to that claim: some requests reached the local machine directly.",
                correct: false,
              },
              {
                text: "Removing unsafe HTML proves that an article’s claims are trustworthy.",
                feedback:
                  "HTML sanitization removes unsafe markup. It does not fact-check content or prove network isolation.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Secure defaults and user-controllable trade-offs",
            path: "../architecture/security/fetching_remote_content.md#user-controllable-trade-offs",
          },
          {
            title: "Resource lifetime and privacy",
            path: "../architecture/security/performance_tradeoff.md",
          },
          {
            title: "Fetching policy and enforcement gaps",
            path: "../architecture/security/fetching_remote_content.md",
          },
        ],
      },
      {
        id: "scale",
        level: "Advanced",
        title: "Know what a performance result measures",
        objective:
          "Tell measured performance apart from estimates and identify what a measurement leaves out.",
        paragraphs: [
          "Xaga expects roughly 240–360 thousand articles per year and is designed for around four times that intake: a library containing millions of articles. A small demonstration can show whether an interaction works, but not how it performs with a library that large.",
          "A performance result is useful only when you know what was timed. A database query might finish quickly while transferring, sorting, and displaying its results takes much longer. The design-scale document separates measurements from estimates and identifies work left out of each measurement.",
          "List virtualization means drawing only the items needed on screen. It can reduce drawing work while Xaga still receives and holds every matching result in memory. When assessing a list feature, specify the library size, number of matches, and whether the timing covers the complete user action.",
        ],
        example:
          "A tag query is quick when it returns a few hundred matches. That does not tell you how the UI behaves when clearing all tag selections returns millions of articles.",
        questions: [
          {
            prompt:
              "Xaga draws only the list items currently needed on screen. What does this limit?",
            answers: [
              {
                text: "How many items are drawn, but not necessarily how many results are loaded into memory.",
                feedback:
                  "Xaga can still receive all matching articles from the database.",
                correct: true,
              },
              {
                text: "All memory use, regardless of library size.",
                feedback: "The full query result may still occupy memory.",
                correct: false,
              },
              {
                text: "The need for database indexes.",
                feedback:
                  "Finding articles and drawing the visible list are separate work.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A document estimates performance for a million articles using a smaller test. How should that result be presented?",
            answers: [
              {
                text: "As an estimate, with its assumptions and the work it leaves out.",
                feedback:
                  "An estimate is not a measurement of the complete operation.",
                correct: true,
              },
              {
                text: "As a measured guarantee for users.",
                feedback: "The larger operation has not been measured.",
                correct: false,
              },
              {
                text: "As irrelevant because the demonstration library is small.",
                feedback:
                  "Xaga is designed for libraries containing millions of articles.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Design target and measurement limits",
            path: "../architecture/runtime/design_scale.md",
          },
          {
            title: "Tag query scaling",
            path: "../architecture/runtime/design_scale.md#tag-query-scaling",
          },
          {
            title: "List rendering",
            path: "../../src/components/list/EntityList.tsx",
          },
        ],
      },
      {
        id: "review",
        level: "Advanced",
        title: "Review a proposal against Xaga’s behavior",
        objective:
          "Review a proposal against Xaga’s existing behavior and explain its consequences.",
        paragraphs: [
          "A proposal promises a cleaner interface. It would remove articles from the list as soon as they are read and discard favorites with unavailable destinations. It would also merge tags without asking when their names match.",
          "Each change affects a behavior taught in this track. The first makes the user lose their place. The second can discard a favorite to temporarily unreadable content. The third performs an irreversible merge without confirmation. Review those consequences alongside the proposed visual simplicity.",
          "Explain the alternatives and evidence to the person making the product decision. If a change is approved, update the lasting documentation with its behavior. Task stories describe work still to do and are deleted when finished, so they cannot be the only record of an approved rule.",
        ],
        example:
          "For an action affecting many articles, ask what changes, what remains visible, whether it works read-only, and what happens if it stops halfway through. A simpler-looking control can still have complicated consequences.",
        questions: [
          {
            prompt:
              "How should you review the proposal to remove read articles, discard unavailable favorites, and merge matching tag names?",
            answers: [
              {
                text: "Explain which existing behaviors change and their consequences before a decision is made.",
                feedback:
                  "The changes affect what is saved and what the user can keep reading, not just appearance.",
                correct: true,
              },
              {
                text: "Implement it because fewer visible items always means simpler UX.",
                feedback:
                  "Showing fewer things does not by itself justify changing these behaviors.",
                correct: false,
              },
              {
                text: "Leave data-loss consequences out of the review because they are implementation details.",
                feedback:
                  "Consequences such as irreversible merge are necessary to the decision.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "Where should the lasting behavior of an approved change be recorded?",
            answers: [
              {
                text: "In the lasting documentation, with a task story describing only work still to do.",
                feedback:
                  "The documentation convention keeps product and engineering rules separate from unfinished tasks.",
                correct: true,
              },
              {
                text: "Only in an active task forever.",
                feedback:
                  "Task stories are deleted when finished, so lasting documentation must not rely on them.",
                correct: false,
              },
              {
                text: "Only in a screenshot.",
                feedback:
                  "A screenshot does not explain which data changes, what happens on failure, or how the feature behaves.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Shared Reedable principles",
            path: "../index.md#durable",
          },
          {
            title: "Documentation conventions",
            path: "../conventions/writing/documentation.md",
          },
          {
            title: "Organization model",
            path: "../architecture/library/organization_model.md",
          },
        ],
      },
    ],
  },
  interface: {
    title: "UX designer / UI developer",
    description:
      "Connect interface behavior to Platform, saved changes, and safe content display.",
    lessons: [
      {
        id: "port",
        level: "Introduction",
        title: "How the UI uses Platform",
        objective:
          "Explain how UI components request work from the Rust backend.",
        paragraphs: [
          "A React component may need to mark an article as read or learn that its bookmark changed. In Xaga, it requests operations and listens for events through the `Platform` interface. The interface declares what the UI can ask for.",
          "`TauriPlatform` implements those methods by communicating with the Rust backend and converting returned data into UI objects. `main.tsx` creates that implementation and supplies it to components through `PlatformContext`. Keep native communication there rather than adding direct native calls to individual components.",
          "A TypeScript interface does not implement its methods or supply data by itself. Running the Vite server still leaves Xaga dependent on `TauriPlatform` and native startup calls, including the call that identifies the current window. Running without Rust would require a mock implementation and replacements for those startup calls.",
        ],
        example:
          "To mark an article read, a component calls `Platform.markEntryRead`. `TauriPlatform` sends the request to Rust, where the writer saves the change. The UI interface itself does not write the file.",
        questions: [
          {
            prompt:
              "A React component needs to mark an article as read. How should it request that operation?",
            answers: [
              {
                text: "Call Xagaropriate `Platform` method.",
                feedback:
                  "`TauriPlatform` handles the native communication behind that interface.",
                correct: true,
              },
              {
                text: "Add a direct native invoke call inside the component.",
                feedback:
                  "That would spread native communication outside the platform implementation.",
                correct: false,
              },
              {
                text: "Write to the library’s Markdown file from the browser.",
                feedback: "Library writes go through the Rust writer.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "Does starting the Vite development server alone let Xaga run without Rust?",
            answers: [
              {
                text: "No. Native startup calls and `TauriPlatform` still need replacements.",
                feedback:
                  "`main.tsx` creates `TauriPlatform` and reads the native window label.",
                correct: true,
              },
              {
                text: "Yes. A TypeScript interface automatically supplies sample data.",
                feedback:
                  "An interface declares methods; it does not implement them.",
                correct: false,
              },
              {
                text: "Yes. The training page already replaces Xaga’s backend.",
                feedback:
                  "The training page is separate from the React interface.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Platform interface",
            path: "../../src/platform/Platform.ts",
          },
          {
            title: "Tauri adapter",
            path: "../../src/platform/TauriPlatform.ts",
          },
          {
            title: "Application startup",
            path: "../../src/main.tsx",
          },
          {
            title: "Code visibility",
            path: "../conventions/code/visibility.md",
          },
        ],
      },
      {
        id: "identity",
        level: "Introduction",
        title: "Article summaries, loaded articles, and collections",
        objective:
          "Recognize Xaga’s UI types and use their fields according to their meaning.",
        paragraphs: [
          'Xaga separates an article summary from its loaded contents. `Entry` includes information such as its ID, title, URL, and read status. `Article` adds the body and annotations. Loading the body does not change the object’s role: both use `__kind: "entry"`.',
          "`Annotation` describes a highlighted passage and its optional comment. Its `comment` field stores that comment. This is different from the separate `Note` type. An action on an annotation must identify that annotation, not just its containing article.",
          "Collections share browsing information without sharing every storage detail. `Entity` provides `id` and `title`; `ManagedEntity` adds fields such as `createdAt` for independently managed records. Feed and Topic have their own records and member lists. The `Site` data type describes articles grouped by a normalized website hostname, without its own creation date or saved member list. The Sites navigation section displays those groups; the `SiteList` component renders that sidebar section.",
          "A type guard checks the object’s fields together with its `__kind` value where required. The kind alone is not enough. A loaded member list can also be incomplete: use `entryCount` for the supplied total, rather than counting `members.length`.",
        ],
        example:
          "A Feed object has ten articles loaded in `members`, while `entryCount` reports 300. Show 300 as its article count. The ten loaded references do not establish the total number of articles.",
        questions: [
          {
            prompt:
              "A Feed’s loaded `members` list has ten articles, but `entryCount` reports more. Which value should its article count show?",
            answers: [
              {
                text: "`entryCount`.",
                feedback:
                  "The loaded `members` list can be incomplete; the supplied summary count covers the collection.",
                correct: true,
              },
              {
                text: "`members.length`.",
                feedback:
                  "That would count only the members loaded into this object.",
                correct: false,
              },
              {
                text: "The average of `entryCount` and `members.length`.",
                feedback:
                  "These describe different things. Averaging them does not produce a valid count.",
                correct: false,
              },
            ],
          },
          {
            prompt: "What does an `Article` object add to an `Entry` summary?",
            answers: [
              {
                text: 'The article body and annotations, while keeping `__kind: "entry"`.',
                feedback:
                  'An `Article` is an `Entry` with its content loaded. Its `__kind` stays `"entry"`.',
                correct: true,
              },
              {
                text: 'A new article kind that replaces `__kind: "entry"`.',
                feedback:
                  'Loading the body does not change the kind. `Article` still uses `__kind: "entry"`.',
                correct: false,
              },
              {
                text: "A `title` field, which an `Entry` summary never has.",
                feedback:
                  "`Entry` summaries already have a `title`. The added fields are content and annotations.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Domain types and type-checking functions",
            path: "../../src/domain.ts",
          },
          {
            title: "Type identity",
            path: "../architecture/interface/type_identity.md",
          },
          {
            title: "Collections",
            path: "../architecture/library/organization_model.md#collections-and-identity",
          },
          {
            title: "Sites sidebar component",
            path: "../../src/components/sidebar/SiteList.tsx",
          },
        ],
      },
      {
        id: "motion",
        level: "Introduction",
        title: "Make the interface work without animation",
        objective: "Apply Xaga’s motion convention to controls and overlays.",
        paragraphs: [
          "Start with an interface that works without animation. In Xaga, base styles must show a complete, usable state. Add animation only inside `prefers-reduced-motion: no-preference`, the CSS query that matches when the user has not requested reduced motion.",
          "This order matters. If a browser does not support the query, it keeps the static base styles. If you animate by default and disable animation only for reduced motion, an unsupported query can leave animation running.",
          "The library’s Refresh button shows how to apply the rule: its base styles have no animation, the query adds spinning, and its title still says “Refresh in progress…”. Apply the same approach to drawer movement, tab transitions, and animations supplied by component libraries.",
        ],
        example:
          "Turn off motion and refresh the library. The user should still know that work is in progress. The disabled button and its title must provide that information without relying on a spinning icon.",
        questions: [
          {
            prompt:
              "You add a busy animation to Xaga’s Refresh button. Which CSS approach follows the motion convention?",
            answers: [
              {
                text: "Start without animation and enable it only inside `prefers-reduced-motion: no-preference`.",
                feedback:
                  "The interface then works without motion for both reduced-motion users and browsers that do not support the query.",
                correct: true,
              },
              {
                text: "Animate by default and disable it only inside `prefers-reduced-motion: reduce`.",
                feedback:
                  "If the browser does not support that query, the default animation remains enabled. Xaga requires a static base.",
                correct: false,
              },
              {
                text: "Use JavaScript to force animation regardless of the motion preference.",
                feedback:
                  "That would ignore the user’s motion preference instead of honoring it.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "The user has requested reduced motion, so Refresh does not spin. How should they know it is still running?",
            answers: [
              {
                text: "The disabled button and its title should explain that a refresh is in progress.",
                feedback: "Motion cannot be the only communication channel.",
                correct: true,
              },
              {
                text: "Nothing should indicate progress until the operation finishes.",
                feedback: "That leaves the static interface incomplete.",
                correct: false,
              },
              {
                text: "The control should be disabled without any explanation.",
                feedback:
                  "Disabling alone does not explain the operation’s state.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Motion convention",
            path: "../conventions/interface/motion.md",
          },
          {
            title: "Refresh button",
            path: "../../src/components/controls/RefreshButton.tsx",
          },
          {
            title: "Inspector motion and focus",
            path: "../architecture/interface/article_inspector.md#responsive-presentation-and-keyboard-access",
          },
        ],
      },
      {
        id: "routing",
        level: "Applied",
        title: "Keep list navigation separate from article selection",
        objective:
          "Keep the current list and the selected article separate when handling navigation.",
        paragraphs: [
          "Opening an article and choosing a different list are separate actions. A list can continue showing the articles you were browsing while the reading pane displays one selected article or annotation. Marking an article read or changing its bookmark updates it without rebuilding that list.",
          "The router stores these choices separately. `collectionId` identifies the Collection whose list is open. `entryId` and `annotationId` identify the article or annotation currently selected in the reading pane. An article opened from Favorites has no `collectionId`. Instead, `isFavorite` says that the list holds that article and its annotations. Selecting an annotation should move the reading pane to that passage without changing which article the list belongs to.",
          "Date headings are presentation of the displayed rows. A list ordered newest first groups them by local calendar day under a pinned heading, while selection and scroll restoration still use row identity. Sorting a Topic by Most Relevant removes the headings without changing which articles are listed.",
          "Queries must follow the latest navigation. If a previous tag query finishes after the user changes their selection, ignore its result. Back and Forward restore selected tag IDs through navigation history; those IDs are not saved as library preferences.",
        ],
        example:
          "Open a favorite article and select an annotation in its list. The reading pane moves to that passage, while the list still contains the same article and its annotations.",
        questions: [
          {
            prompt:
              "Which action should leave the same articles in the list you are browsing?",
            answers: [
              {
                text: "Changing the bookmark color of an article already in that list.",
                feedback:
                  "Its bookmark changes, but the current list is preserved.",
                correct: true,
              },
              {
                text: "Choosing another Feed or Topic.",
                feedback: "Choosing another collection asks for a new list.",
                correct: false,
              },
              {
                text: "Changing which tags are selected.",
                feedback:
                  "Changing selected tags asks for a new matching set of articles.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "You change the selected tags while a query is running. The old query finishes after the new one. Which result should remain on screen?",
            answers: [
              {
                text: "Ignore the old result because it belongs to the previous selection.",
                feedback:
                  "The displayed list must match the user’s latest selection.",
                correct: true,
              },
              {
                text: "Display the old result because it arrived last.",
                feedback:
                  "Response order does not determine which selection is current.",
                correct: false,
              },
              {
                text: "Save both selections in `library.yaml`.",
                feedback:
                  "These selections belong to navigation history, not library-version metadata.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "List and article-favorite behavior",
            path: "../architecture/interface/list_view.md",
          },
          {
            title: "Router",
            path: "../../src/hooks/useRouter.tsx",
          },
          {
            title: "List implementation",
            path: "../../src/components/list/EntityList.tsx",
          },
        ],
      },
      {
        id: "inspector",
        level: "Applied",
        title: "Know what the Inspector is inspecting",
        objective:
          "Distinguish what is being inspected from where the Inspector appears.",
        paragraphs: [
          "The Inspector offers Related, Topics, and Tags for articles, stored PDFs with an Entry, and annotations. The bookmark pop-up in the reading pane toolbar handles a whole-document comment and bookmark color. The annotation pop-up handles a passage comment and highlight color. Leaving either comment field saves its edits. Both pop-ups show saved values in a read-only library. Use Show annotation details in the annotation pop-up to inspect the passage.",
          "Choose Topics in the Inspector to see Topics ranked by similarity to the article or annotation. Select a title to browse that Topic. A drawer closes when you select a Topic. The inline panel stays open. Each Topic uses its own threshold to determine membership.",
          "For an article, the Inspector uses a side panel, 320 CSS pixels wide at the default text size, when the reading pane’s container is at least 700 CSS pixels wide. The Article details button in the toolbar shows and hides the panel, and Xaga remembers the choice. With less space, the button opens the Inspector as a drawer over the window. Measure the reading pane’s container, not the whole browser window. Annotation details always use the drawer, even on a wide layout.",
          "Opening and closing inspection must preserve the reading position. The drawer needs an accessible name, a Close action, Escape dismissal, and focus kept inside while it is open. On closing, return focus to its opener or the reading pane if the opener is gone. Article and Annotation tab choices remain separate for the session.",
        ],
        example:
          "A browser window is 1,000 pixels wide, but surrounding panes leave only 600 pixels for the reading pane. Article inspection uses the drawer because the reading pane itself is narrower than 700 pixels.",
        questions: [
          {
            prompt:
              "You inspect an Annotation while the reading pane is wide enough for an Article side panel. Where should Annotation inspection open?",
            answers: [
              {
                text: "In the Inspector drawer.",
                feedback: "Annotation inspection always uses the drawer.",
                correct: true,
              },
              {
                text: "In the Article side panel, replacing its Article.",
                feedback:
                  "The Article panel continues to inspect the Article; the drawer inspects the Annotation.",
                correct: false,
              },
              {
                text: "In a new browser window.",
                feedback: "That is not the documented interface.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "When should Article inspection use the side panel rather than a drawer?",
            answers: [
              {
                text: "When the reading pane’s container is at least 700 CSS pixels wide.",
                feedback:
                  "Measure the space available to the reading pane, after other panes take their space.",
                correct: true,
              },
              {
                text: "Whenever the browser window is at least 700 pixels wide.",
                feedback:
                  "The reading pane can be narrower than the browser window.",
                correct: false,
              },
              {
                text: "Whenever the article has a wide image.",
                feedback:
                  "Article image width does not determine the panel layout.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Inspector behavior",
            path: "../architecture/interface/article_inspector.md",
          },
          {
            title: "Inspector implementation",
            path: "../../src/components/content/Inspector.tsx",
          },
          {
            title: "Selected article and Inspector layout",
            path: "../../src/components/content/EntityView.tsx",
          },
        ],
      },
      {
        id: "tags-view",
        level: "Applied",
        title: "Browse articles with several tags",
        objective:
          "Explain which articles appear when tags are selected and preserve those selections through updates.",
        paragraphs: [
          "Selecting Research and History in Tags shows articles and annotations carrying both tags directly. This is an intersection: every selected tag must be present on the same entity. With no tags selected, Tags browsing has the same article and annotation membership as All Items under the current filters.",
          "While tags are selected, Unread shows tagged articles that are unread. Saved and All show the same results because every item in the scope carries a selected tag. The sidebar and narrow-layout header share the same selected tag IDs. The sidebar selects one tag at a time; the header lets users select several.",
          "To narrow the lists by tag or words instead, use Filter library in the sidebar's filter panel. It narrows collections together with their current reading-state filter. The list header has no separate filter input.",
          "A rename changes the displayed name while retaining the selected ID. If a selected tag is missing from refreshed tag data, keep it as “Unavailable Tag” and allow deselection. Dropping it silently would show articles that no longer meet the original request. Explicitly deleting a tag removes its selection, but preserves the current list until the next refresh or navigation.",
        ],
        example:
          "Research and History are selected. Research temporarily disappears from refreshed tag data. Keep an Unavailable Tag selection instead of silently changing the request to “History only.”",
        questions: [
          {
            prompt:
              "You select Research and History in Tags. Which articles should appear?",
            answers: [
              {
                text: "Articles with both tags.",
                feedback:
                  "Selecting several tags means every selected tag must be present.",
                correct: true,
              },
              {
                text: "Articles with either tag.",
                feedback:
                  "That would show articles missing one of the selected tags.",
                correct: false,
              },
              {
                text: "Annotations belonging to either Topic.",
                feedback:
                  "Tags browsing includes articles and annotations by their direct tag assignments.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A selected tag is missing from refreshed tag data. What should the UI do?",
            answers: [
              {
                text: "Keep it selected as Unavailable Tag and allow the user to deselect it.",
                feedback:
                  "Silently dropping it would change which articles match the user’s selection.",
                correct: true,
              },
              {
                text: "Display its UUID in place of its name.",
                feedback:
                  "Internal IDs should not become user-facing tag names.",
                correct: false,
              },
              {
                text: "Clear all selected tags.",
                feedback:
                  "That would change the user’s selection without asking.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Tags browsing behavior",
            path: "../architecture/interface/list_view.md#tag-browsing",
          },
          {
            title: "Article queries and tag storage",
            path: "../architecture/library/tags.md",
          },
          {
            title: "Router state",
            path: "../../src/hooks/useRouter.tsx",
          },
        ],
      },
      {
        id: "rendering",
        level: "Advanced",
        title: "Check saved content before displaying it",
        objective:
          "Explain why saved content is checked again before display and what those checks do.",
        paragraphs: [
          "A saved article can contain unsafe HTML, even if it was checked before saving. It may have been edited externally, imported, or written by an older version. Check it again when preparing it for display.",
          "`markdownPipeline` converts Markdown and embedded HTML to HTML, then uses `DOMPurify` to remove unsafe markup. That removal is called sanitization. `buildEntryHtml` prepares the document shown in the reading pane, and `HtmlReader` displays it in an iframe, an embedded document with restrictions on what it can do.",
          "Content Security Policy (CSP) supplies additional rules for scripts and resource loading. Each protection needs its own evidence. A test showing that an unsafe attribute is removed does not prove that WebKit blocks network requests. Native tests have found requests to loopback, the user’s own machine, that bypass the configured proxy.",
        ],
        example:
          "An externally edited article includes HTML with an event handler that could run code. The display pipeline must remove it, even though the file is already in the library.",
        questions: [
          {
            prompt:
              "Why remove unsafe markup again when displaying a saved article?",
            answers: [
              {
                text: "The saved file may have changed, and earlier checks do not guarantee it is safe to display now.",
                feedback:
                  "Read-time checks apply to all saved content, regardless of where it came from.",
                correct: true,
              },
              {
                text: "Only because it came from a remote feed.",
                feedback:
                  "Imported, locally edited, and user-authored saved content need the same checks.",
                correct: false,
              },
              {
                text: "To prove that the article’s claims are true.",
                feedback: "Removing unsafe markup does not fact-check content.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A test confirms that unsafe HTML is removed before display. What does that result establish?",
            answers: [
              {
                text: "The tested HTML removal works; native network restrictions still need separate checks.",
                feedback:
                  "Native WebKit networking and other protections need separate tests.",
                correct: true,
              },
              {
                text: "WebKit can never make a request to the user’s own machine.",
                feedback: "The native docs record bypass observations.",
                correct: false,
              },
              {
                text: "The installed embedding model files have been verified.",
                feedback:
                  "Model files are verified separately in the backend; this HTML test says nothing about them.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Read-time content handling",
            path: "../architecture/security/handling_persisted_content.md",
          },
          {
            title: "Markdown sanitation",
            path: "../../src/text/markdownPipeline.ts",
          },
          {
            title: "HTML preparation for the reading pane",
            path: "../../src/text/buildEntryHtml.ts",
          },
          {
            title: "Reading-pane implementation",
            path: "../../src/components/content/HtmlReader.tsx",
          },
        ],
      },
      {
        id: "diagnostics",
        level: "Advanced",
        title: "Explain a loading failure without losing the article",
        objective:
          "Keep error messages and loading indicators associated with the correct article-loading attempt.",
        paragraphs: [
          "If an article reload fails, keep the saved article visible and explain the failure. Details opens a diagnostic record for that specific attempt. Its ID connects the UI and Rust records, and Copy diagnostics copies the record as plain-text JSON rather than executable HTML.",
          "Keep later notifications separate. A warning about a website icon joins the queue instead of replacing the current notification or its Details link. A notification with diagnostics stays until dismissed; opening or closing Details does not dismiss it.",
          "Open Error Console revisits the notification after its toast disappears. View → Error Console opens the same session history. Closing that window keeps history; quitting Xaga clears it. Repeated errors group by type, operation, and target, while a multi-Feed refresh keeps each failed Feed separate. Diagnostic records can expire before their retained error summaries.",
          "Loading state also belongs to a specific attempt. Navigating from Article A to Article B cancels A’s frontend attempt; a late result from A must not clear B’s loading indicator. Read diagnostic messages literally: “image capture enabled” reports a setting, not that a download started or succeeded. History is size-limited, so a missing event is not proof that work never happened.",
        ],
        example:
          "Article A fails to reload. While its error notification is visible, another article produces an website-icon warning. The first notification must still open A’s diagnostic record.",
        questions: [
          {
            prompt:
              "A warning about a website icon arrives while an error notification with Details is visible. What should happen?",
            answers: [
              {
                text: "Queue the warning without replacing the current notification or its Details link.",
                feedback:
                  "Each notification must remain connected to its own loading attempt.",
                correct: true,
              },
              {
                text: "Replace the current notification with the latest message.",
                feedback:
                  "That could remove access to the error the user is investigating.",
                correct: false,
              },
              {
                text: "Display the warning’s technical data as HTML.",
                feedback:
                  "Diagnostic data must be displayed and copied as plain text.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A diagnostic record says “image capture enabled.” Does that mean an image was downloaded?",
            answers: [
              {
                text: "No. The setting allowed capture; a separate result is needed to show a download happened.",
                feedback:
                  "Separate diagnostic records report whether capture was allowed, attempted, and completed.",
                correct: true,
              },
              {
                text: "Yes. It means every article image was downloaded.",
                feedback: "Enabled is not a result.",
                correct: false,
              },
              {
                text: "Yes. It means no image download could have failed.",
                feedback: "The preference says nothing about outcomes.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Article-loading diagnostics",
            path: "../architecture/runtime/article_loading_diagnostics.md",
          },
          {
            title: "Frontend loading-attempt tracking",
            path: "../../src/utils/ArticleLoadAttempt.ts",
          },
          {
            title: "Native diagnostic collector",
            path: "../../src-tauri/src/article_diagnostics.rs",
          },
        ],
      },
      {
        id: "review",
        level: "Advanced",
        title: "Review the behavior a screenshot cannot show",
        objective:
          "Review behavior when requests overlap or fail, as well as when they succeed.",
        paragraphs: [
          "An interface review needs more than a successful screenshot. Check which article or annotation is selected, which list is open, what has actually been saved, which requests are unfinished, and where keyboard focus goes.",
          "Use repeatable examples for loading, empty, unavailable, read-only, and failed states. These are different situations. A list that has not loaded should not claim to be empty, and a failed save should not look successful.",
          "Test the part that changed. Component tests can check the Inspector selection and focus; navigation tests can check late query results; native WebKit tests can check engine-specific behavior. Keep helpers local until another file needs them, so a UI refactor does not expose unnecessary APIs.",
        ],
        example:
          "Begin inspecting Article A, then switch to Article B before A’s lookup finishes. The completed lookup for A must not replace B’s information. Repeat with an Annotation and check focus when the drawer closes.",
        questions: [
          {
            prompt:
              "Which test could reveal a wrong Inspector selection that a screenshot misses?",
            answers: [
              {
                text: "Switch to another inspected article or annotation before the first lookup finishes.",
                feedback:
                  "The earlier result must not overwrite the newly inspected object.",
                correct: true,
              },
              {
                text: "Display one fully loaded article and stop there.",
                feedback:
                  "That does not test what happens when requests overlap.",
                correct: false,
              },
              {
                text: "Replace every empty state with a spinner.",
                feedback:
                  "That hides the difference between loading and genuinely empty data.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A helper function is used only within one file. Should it be exported?",
            answers: [
              {
                text: "Keep it local until another file actually needs it.",
                feedback:
                  "This avoids creating an unnecessary dependency other files can rely on.",
                correct: true,
              },
              {
                text: "Export it because another file might need it someday.",
                feedback:
                  "A hypothetical caller does not justify a larger public interface.",
                correct: false,
              },
              {
                text: "Add an `index.ts` file that re-exports every helper.",
                feedback:
                  "The project rejects broad re-export files that expose more than callers need.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Inspector behavior",
            path: "../architecture/interface/article_inspector.md",
          },
          {
            title: "Code visibility",
            path: "../conventions/code/visibility.md",
          },
          {
            title: "Xaga domain vocabulary",
            path: "../conventions/vocabulary/semantic_vocabulary.md",
          },
          {
            title: "Inspector interaction tests",
            path: "../../src/components/content/EntityView.inspector.test.tsx",
          },
        ],
      },
    ],
  },
  engineering: {
    title: "Architect / Backend engineer",
    description:
      "Understand how the backend saves data, schedules work, recovers from interruption, and checks untrusted input.",
    lessons: [
      {
        id: "layers",
        level: "Introduction",
        title: "Follow a change from command to file to database",
        objective:
          "Identify which work belongs in core, a Tauri command handler, and the CLI.",
        paragraphs: [
          "When the UI asks Rust to do something, a Tauri command handler receives the request. In Xaga, the handler coordinates the operation: call core to save the change, wait for success, then queue any database update that follows.",
          "`xaga-core` implements file operations and shared logic. Those operations do not choose embedding jobs. The command-line interface (CLI) handles terminal input and output, database management, and the terminal presentation of explicit library upgrades. Core implements conversion and cache reconciliation for both the CLI and app. Put each part where its responsibility belongs, regardless of which caller needed it first.",
          "The bookmark commands show the sequence. A handler gets `LibraryWriter`, waits for the color to be saved, and queues `UpdateState` with that saved color. The database receives the known change without inferring it from a file event. Likewise, shared validation can belong in core while CLI progress printing remains in the CLI.",
        ],
        example:
          "For a bookmark-color change, identify three steps: the command receives the request, the writer saves the file, and a queued job updates the database. A failed file write must not be reported as a successful change.",
        questions: [
          {
            prompt:
              "A bookmark command has successfully saved the new color to the article file. Where should `UpdateState` be queued?",
            answers: [
              {
                text: "In the command handler, after the writer succeeds.",
                feedback:
                  "The handler coordinates saving the file and updating its database copy.",
                correct: true,
              },
              {
                text: "Inside core’s file-patching function.",
                feedback:
                  "Core’s file operations do not manage the embedding queue.",
                correct: false,
              },
              {
                text: "In a file watcher that infers what changed.",
                feedback:
                  "The command already knows the action and its saved result.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A CLI command needs validation and progress printing. Which part belongs in core?",
            answers: [
              {
                text: "Validation, with printing left to the CLI.",
                feedback:
                  "Core can share the logic without taking responsibility for console output.",
                correct: true,
              },
              {
                text: "Console formatting because the CLI first needed the operation.",
                feedback:
                  "The first caller does not decide which layer owns each responsibility.",
                correct: false,
              },
              {
                text: "Argument parsing and exit-code decisions.",
                feedback: "Those belong to the command-line interface.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Layer ownership",
            path: "../architecture/runtime/layer_ownership.md",
          },
          {
            title: "Carry intent end-to-end",
            path: "../architecture/runtime/carry_intent_end_to_end.md",
          },
          {
            title: "Bookmark orchestration",
            path: "../../src-tauri/src/commands/bookmarks.rs",
          },
        ],
      },
      {
        id: "authority",
        level: "Introduction",
        title: "Know which files own the data",
        objective:
          "Identify which file owns a value before changing it or rebuilding its database copy.",
        paragraphs: [
          "Xaga saves library content in files and uses LanceDB to query a database copy. The files are the source of truth: recovery must be able to rebuild the database from them. Command handlers apply saved user actions to the database; recovery reconciles it with the files.",
          "Different files own different facts. `Entry` is the article type used by the code. Its Markdown file stores article content, read status, color, tags, and annotations. Feed Atom files store Feed membership. Topic Markdown stores the title, summary, and similarity threshold. `favorites.yaml` stores favorites, `tags.yaml` stores tag IDs and unfinished tag operations, and `library.yaml` stores library-version information.",
          "A Topic’s results depend on similarity to the Topic’s embedding. Tags preserve the associations people make directly. A content checksum can detect edits to text while reading state and tags can change independently.",
        ],
        example:
          "Tag an article without editing its text. The content checksum stays the same, and recovery still needs to update the indexed tag assignment.",
        questions: [
          {
            prompt:
              "What determines which items appear when you sort a Topic by Most Relevant?",
            answers: [
              {
                text: "Each item’s similarity to the Topic and the Topic’s threshold.",
                feedback:
                  "The threshold determines which items appear. The similarity score determines their order.",
                correct: true,
              },
              {
                text: "Any tag with the same name as the Topic.",
                feedback:
                  "A tag assignment belongs to the article or annotation. Topic browsing uses similarity.",
                correct: false,
              },
              {
                text: "Whatever the last UI component loaded.",
                feedback: "The Topic query determines the results.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "The article text has not changed, so its content checksum is unchanged. Why might recovery still need to update LanceDB?",
            answers: [
              {
                text: "Read status, color, or tags can change without changing the article content.",
                feedback:
                  "Recovery needs checks that detect these changes separately.",
                correct: true,
              },
              {
                text: "Checksums are never useful.",
                feedback:
                  "A checksum can detect changes to the content it covers.",
                correct: false,
              },
              {
                text: "After startup, the database replaces the files as the source of truth.",
                feedback:
                  "The database remains a copy that can be rebuilt from files.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Data ownership and derived indexes",
            path: "../architecture/library/library_layout.md#data-ownership-and-derived-indexes",
          },
          {
            title: "LanceDB write paths",
            path: "../architecture/runtime/single_writer_library_lock.md#lancedb-write-paths",
          },
          {
            title: "Recovery overview",
            path: "../../crates/xaga-core/src/recovery/README.md",
          },
          {
            title: "Topic commands",
            path: "../../src-tauri/src/commands/topics.rs",
          },
        ],
      },
      {
        id: "locks",
        level: "Introduction",
        title: "Protect a library and serialize edits to each file",
        objective:
          "Distinguish the library lock, per-file write queues, and the lock for shared settings.",
        paragraphs: [
          "The library lock prevents two cooperating processes from writing the same library. It is an exclusive operating-system `flock` on `xaga.lock`, tied to an open file handle. The OS releases it when that handle closes, including on process exit. A leftover lock file does not mean the lock is still held.",
          "One process can still have two operations trying to edit the same article. `LibraryWriter` prevents that conflict with a per-file lane: a queue that reads the current file, applies a change, and saves it before starting the next operation. Other files can be processed in parallel. Atomic rename prevents a half-written file from being visible; it does not by itself prevent one edit overwriting another.",
          "The account lock on `settings.json` protects settings and model downloads shared across libraries. It is separate from a particular library’s lock. Operations inside the process share it, and a settings replacement transfers the lock to the new file without a gap. A stale-view check also detects settings that changed since the caller read them.",
        ],
        example:
          "Two Annotation edits start for the same article. Even though the process holds the library lock, they must use the same file queue. Otherwise both could read the old article and the second save could erase the first edit.",
        questions: [
          {
            prompt:
              "Why does a process holding the library lock still need a separate write queue for each file?",
            answers: [
              {
                text: "Its own concurrent operations could otherwise read the same old file and overwrite one another’s edits.",
                feedback:
                  "The library lock excludes other processes. The per-file queue also prevents overlapping edits inside the one writing process.",
                correct: true,
              },
              {
                text: "Atomic rename lets readers see half-written files.",
                feedback:
                  "Atomic rename prevents readers from seeing partial file contents. It does not prevent two operations from saving competing edits.",
                correct: false,
              },
              {
                text: "Every file needs a separate process.",
                feedback:
                  "The same process can handle many files, with one serialized queue for each file.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "Two Xaga processes open different libraries but both update `settings.json`. What coordinates their writes?",
            answers: [
              {
                text: "The account lock on `settings.json`.",
                feedback:
                  "Settings are shared across libraries for the same machine and user.",
                correct: true,
              },
              {
                text: "Only the first library’s `xaga.lock`.",
                feedback:
                  "That lock protects its library, not shared settings.",
                correct: false,
              },
              {
                text: "Nothing, because the library paths differ.",
                feedback:
                  "The Xaga processes still share settings and model resources.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Library lock and writer lanes",
            path: "../architecture/runtime/single_writer_library_lock.md",
          },
          {
            title: "Account lock and rotation",
            path: "../architecture/runtime/single_writer_account_lock.md",
          },
          {
            title: "Writer implementation",
            path: "../../crates/xaga-core/src/library_writer/mod.rs",
          },
          {
            title: "Atomic files and locks",
            path: "../../crates/xaga-core/src/fs.rs",
          },
        ],
      },
      {
        id: "priority",
        level: "Applied",
        title: "Choose queue priority by urgency",
        objective:
          "Assign queue priority by urgency and preserve each queue’s shutdown rules.",
        paragraphs: [
          "A queued `Message` describes the work; its `Tier` determines which work runs first. The embedding service handles Control, Interactive, Regular, and Maintenance in that order. Choose the tier by who needs the result and how soon, not simply by how expensive the job is.",
          "When the user adds a feed, they are waiting for articles to appear. The database update can therefore be Interactive, while creation of embedding vectors runs as Regular. A vector is a numerical representation of content used for semantic features. Recovery can create vectors as Maintenance because that work is not serving a newly requested result.",
          "`LibraryWriter` has its own Interactive and Regular queues, with different shutdown rules from the embedding service. Its Interactive backlog must finish because it can contain unsaved user input. Regular backlog may be dropped, so it must contain only work that can be recreated. Queued database work in the embedding service can be dropped and repaired by recovery.",
        ],
        example:
          "A large operation requested by the user can be urgent; a small background repair can wait. `Shutdown` also needs immediate attention even when finishing it is expensive.",
        questions: [
          {
            prompt:
              "The same embedding job can run after a user save or during background recovery. What should determine its priority?",
            answers: [
              {
                text: "Who needs the result and how urgently they need it.",
                feedback: "The cost of the work is a separate consideration.",
                correct: true,
              },
              {
                text: "Whether the action runs the model.",
                feedback: "The same kind of action can have different urgency.",
                correct: false,
              },
              {
                text: "Always putting large batches in Maintenance.",
                feedback:
                  "A user can be waiting for a result from a large operation.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "Which work is safe to put in `LibraryWriter`’s Regular queue?",
            answers: [
              {
                text: "Work that can be recreated if its queued write is dropped during shutdown.",
                feedback:
                  "Regular backlog may be dropped; unrecoverable user input must not be placed there.",
                correct: true,
              },
              {
                text: "An unsaved Annotation because it is small.",
                feedback:
                  "A small amount of user-authored content can still be irreplaceable.",
                correct: false,
              },
              {
                text: "Any write, because recovery can recreate lost user input.",
                feedback:
                  "Recovery works from saved files; it cannot recreate input that never reached them.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Priority definition",
            path: "../architecture/runtime/definition_of_priority.md",
          },
          {
            title: "Embedding queue and jobs",
            path: "../../crates/xaga-core/src/embeddings/service.rs",
          },
          {
            title: "Writer admission and shutdown",
            path: "../architecture/runtime/single_writer_library_lock.md#in-process-write-serialization",
          },
        ],
      },
      {
        id: "crashes",
        level: "Applied",
        title: "Plan for interruption between writes",
        objective:
          "Describe what survives interruption between writes and how recovery detects unfinished work.",
        paragraphs: [
          "If the process is forcibly terminated, it can stop between any two saved writes. Plan for the file to have changed while the database has not. Graceful shutdown is a separate case: the embedding service handles `Shutdown` between processing iterations, but that handling cannot protect against a crash inside an iteration.",
          "Write order decides what survives. Feed persistence saves article files before listing them in the feed’s membership file. Image bytes are saved before Markdown refers to them. An unused saved image can be cleaned up; a saved reference without its bytes is unusable.",
          "Recovery needs a check for each unfinished change. It compares read status and color separately from content checksums. A late Annotation embedding must also check the current database row before updating its vector. If the Annotation was deleted or changed, the old job must not recreate it or overwrite its newer data.",
        ],
        example:
          "Xaga saves a new bookmark color, then crashes before `UpdateState` runs. On restart, recovery finds the saved color in Markdown and updates the database. Unchanged article text does not need another embedding.",
        questions: [
          {
            prompt:
              "Xaga is forcibly terminated after saving an article’s color but before updating LanceDB. What should happen on recovery?",
            answers: [
              {
                text: "Read the saved color and update the database row.",
                feedback:
                  "The file survived, and recovery checks color separately from article content.",
                correct: true,
              },
              {
                text: "Replace the file’s color with the old database value.",
                feedback:
                  "That would make the derived database override the source file.",
                correct: false,
              },
              {
                text: "Assume no partial state is possible because both steps ran in one service-loop iteration.",
                feedback:
                  "Forced termination can interrupt the operation between writes.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "An Annotation is deleted while an older embedding job for it is still running. Which outcome would be a bug?",
            answers: [
              {
                text: "The old job recreates the deleted Annotation database row or writes older metadata back.",
                feedback:
                  "An old result must not undo a later deletion or restore older data.",
                correct: true,
              },
              {
                text: "The old job checks whether the database row still exists before updating it.",
                feedback:
                  "Checking the current database row is required to avoid recreating deleted data.",
                correct: false,
              },
              {
                text: "The job changes only the vector on a database row that still matches its input.",
                feedback:
                  "For an existing database row that still matches the input and needs its vector, this limited update is allowed.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Crash consistency",
            path: "../architecture/runtime/crash_consistency.md",
          },
          {
            title: "Queued vector completion",
            path: "../architecture/runtime/crash_consistency.md#queued-vector-completion",
          },
          {
            title: "Persistence implementation",
            path: "../../crates/xaga-core/src/persistence/articles.rs",
          },
        ],
      },
      {
        id: "transitions",
        level: "Applied",
        title: "Record unfinished work before changing many files",
        objective:
          "Explain how tag operations record unfinished work and what their completion does not prove.",
        paragraphs: [
          "A tag rename can affect many article files, so it cannot be treated as one indivisible save. Xaga records the tag’s ID, names, and unfinished operation in `tags.yaml`. Article files keep readable tag names; LanceDB keeps the corresponding IDs.",
          "Before changing a batch of files, save which article IDs are pending. After the batch succeeds, save a checkpoint describing completed progress. Retry can then finish a partly processed batch. Each article still uses its own writer lane, and the registry uses the tags lane. Revision checks prevent an older worker from advancing newer progress.",
          "The operation uses indexed candidates and saved pending work, rather than checking every source file for completion. A missed article can keep an old tag name and later cause discovery to create a separate tag with that name. Names are reserved while the operation is active to prevent conflicts; completion releases the reservations.",
        ],
        example:
          "Research is being deleted from a batch of articles. Save the pending article IDs before editing those files. If the process stops halfway through, recovery can retry those IDs even if the database has since been rebuilt.",
        questions: [
          {
            prompt:
              "A tag operation is about to change its next batch of article files. When should it save the IDs of those pending articles?",
            answers: [
              {
                text: "Before changing those files.",
                feedback:
                  "If the process stops during file changes, the batch must already be saved for retry.",
                correct: true,
              },
              {
                text: "Only after the entire library is processed.",
                feedback:
                  "That would leave no saved batch to resume after interruption.",
                correct: false,
              },
              {
                text: "Only in LanceDB.",
                feedback:
                  "The operation must remain resumable even when the database cache is rebuilt.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A tag rename finishes, but an article missing from the index still has the old tag name. What can happen later?",
            answers: [
              {
                text: "Discovery can create a separate tag with that old name.",
                feedback:
                  "Completion does not scan every file or keep the old name reserved permanently.",
                correct: true,
              },
              {
                text: "The rename’s completion proves that every article file was checked.",
                feedback:
                  "Completion covers indexed candidates and pending work, not a complete source scan.",
                correct: false,
              },
              {
                text: "The old name remains permanently blocked.",
                feedback: "Completion releases the name reservation.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Tag storage and unfinished operations",
            path: "../architecture/library/tags.md",
          },
          {
            title: "Checkpoint ordering",
            path: "../architecture/runtime/crash_consistency.md#tag-definitions-and-transitions",
          },
          {
            title: "Rename implementation",
            path: "../../crates/xaga-core/src/tags/rename.rs",
          },
          {
            title: "Merge implementation",
            path: "../../crates/xaga-core/src/tags/merge.rs",
          },
        ],
      },
      {
        id: "versions",
        level: "Applied",
        title: "Version the library, not just Xaga",
        objective:
          "Explain when a library version changes and why opening a library does not upgrade it.",
        paragraphs: [
          "Xaga’s application version and a library’s stored format version are related but separate facts. Each library records its completed `major.minor` in `library.yaml`. A patch, prerelease, or build suffix does not define a new library format. Installing a new version of Xaga does not rewrite existing library versions.",
          "The app and CLI call the same core converter while holding the library write lock. Close other windows using the library. In the app, choose `Backup and Upgrade` to create an archive in a folder you choose, outside the library, before conversion, or `Upgrade` if you already made a backup. The archive excludes index files. Returning requires restoring a backup. Version 0.17 or earlier and libraries whose version cannot be determined offer only `Quit`. A newer library offers `Upgrade Xaga`. Conversion progress and retry remain read-only; success restarts Xaga and normal startup checks write access again. It records the target version before conversion starts and keeps the last completed version until both files and database have been reconciled. If interrupted, the same or a newer Xaga can retry from the original completed version.",
          "Xaga checks this metadata before starting a writer or embedding service. A missing, different, incomplete, or unreadable version opens read-only without rewriting the manifest, creating a cache, or running recovery. A missing manifest does not prove any particular older format. During major version 0, a storage-model change requires a minor-version increment.",
        ],
        example:
          "An upgrade from library format 0.13 to 0.14 stops halfway through. The manifest still records completed 0.13 and pending 0.14. A retry must finish conversion and reconciliation before completing its target; a newer Xaga can resume and upgrade to its own version.",
        questions: [
          {
            prompt:
              "When may an upgrade mark the target library version as complete?",
            answers: [
              {
                text: "After the files are converted and the database has been updated to agree with them.",
                feedback:
                  "The target is complete only when both conversion and database reconciliation have succeeded.",
                correct: true,
              },
              {
                text: "As soon as the user selects the target version.",
                feedback:
                  "The target must remain pending while conversion or reconciliation is unfinished.",
                correct: false,
              },
              {
                text: "Whenever a newer version of Xaga opens the library.",
                feedback:
                  "Opening Xaga does not perform an explicit upgrade or change a library’s stored version.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "Xaga opens a library with no version manifest. What should startup do?",
            answers: [
              {
                text: "Open read-only without creating version metadata or guessing an older format.",
                feedback:
                  "An explicit upgrade is needed to establish the library version.",
                correct: true,
              },
              {
                text: "Assume the oldest supported format and save that version immediately.",
                feedback:
                  "A missing file does not establish which format the library uses.",
                correct: false,
              },
              {
                text: "Use the version of the library opened before this one.",
                feedback: "Each library has its own version metadata.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Library version rules",
            path: "../architecture/library/library_version.md",
          },
          {
            title: "Explicit upgrade",
            path: "../library_upgrade.md",
          },
          {
            title: "Release and storage versions",
            path: "../development/release_cycle.md",
          },
          {
            title: "Manifest API",
            path: "../../crates/xaga-core/src/library/manifest.rs",
          },
        ],
      },
      {
        id: "security",
        level: "Advanced",
        title: "Check network destinations and native command arguments",
        objective:
          "Identify what untrusted callers can make a network request or native command do.",
        paragraphs: [
          "A network request starts with a destination hostname. DNS can return several IP addresses for it. Xaga’s proxy checks every address and refuses the whole destination if any is disallowed. It connects to a validated address without resolving the hostname again. These checks apply to requests reaching the proxy; native WebKit tests have shown loopback requests that bypass it.",
          "Check the stage a resource limit applies to. In a native image recovery test, WebKit received an oversized image document before the loader's 8 MiB readback limit refused to send it to Rust. The loader deadline bounded waiting for a stalled response. Separate these observations when reviewing transfer size, validation, or cleanup.",
          "Destination checks do not make returned content safe. Captured article bodies are sanitized before saving: unsafe markup is removed. Stored content is checked again before display. Resource limits and model verification address other risks. A passing check at one step is not evidence for every other step.",
          "Native commands also need to restrict what the caller can choose. `command_registry.json` defines Tauri command registration and permissions, while window and library-write checks add separate restrictions. Keep a user-selected import path in Rust from file dialog through file operation. Letting JavaScript supply an arbitrary path could let it read or overwrite a different file.",
        ],
        example:
          "The import menu opens a native file dialog in Rust, then passes the selected path directly to the Rust import function. A compromised webview cannot use that flow to supply its own arbitrary path.",
        questions: [
          {
            prompt:
              "DNS returns both public and private IP addresses for one hostname. Why does the proxy refuse the destination?",
            answers: [
              {
                text: "Every address must be allowed; a public address must not hide a disallowed one.",
                feedback:
                  "The proxy checks the whole result before connecting to a validated address.",
                correct: true,
              },
              {
                text: "Only the first address matters.",
                feedback:
                  "Another returned address could lead to a disallowed destination.",
                correct: false,
              },
              {
                text: "Refusing the address proves that all page HTML is safe.",
                feedback: "Destination checks do not check the page’s markup.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "Where should an import operation handle the path selected in a file dialog?",
            answers: [
              {
                text: "In Rust, keeping the dialog and the authorized file operation together.",
                feedback:
                  "The webview should not be able to supply an arbitrary filesystem path.",
                correct: true,
              },
              {
                text: "In a webview-callable command that reads any path JavaScript passes.",
                feedback:
                  "That would let the caller choose files outside the intended operation.",
                correct: false,
              },
              {
                text: "Only in CSS.",
                feedback:
                  "CSS cannot carry out or authorize native file access.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Fetching controls and gaps",
            path: "../architecture/security/fetching_remote_content.md",
          },
          {
            title: "Observed image navigation and stall bounds",
            path: "../architecture/security/fetching_remote_content.md#observed-image-navigation-and-stall-bounds",
          },
          {
            title: "Command surface",
            path: "../architecture/security/command_surface.md",
          },
          {
            title: "Command registry",
            path: "../../src-tauri/command_registry.json",
          },
          {
            title: "Native imports",
            path: "../../src-tauri/src/native/feeds.rs",
          },
          {
            title: "Checking saved content before display",
            path: "../architecture/security/handling_persisted_content.md",
          },
        ],
      },
      {
        id: "model-verification",
        level: "Advanced",
        title: "Understand what model verification establishes",
        objective:
          "Explain what model checksums establish, what they do not, and how verification failure behaves.",
        paragraphs: [
          "Xaga’s model manifest records an exact revision and expected SHA-256 hashes. A hash is a value calculated from a file’s bytes. Xaga compares downloaded files with the expected hashes before installation, and checks installed files again before loading them into fastembed or ONNX Runtime.",
          "The loader uses the same bytes it checked, rather than checking one file and rereading a potentially changed copy. Matching hashes establish that these are the selected model files. They do not establish that the model or its publisher is harmless. The expected hashes and Xaga binary containing them must themselves be trusted.",
          "Xaga checks for the model locally after the library startup gate. When a file is missing, browsing can continue and any download requires confirmation. Turning indexing off keeps file-backed All Items and Feeds available and skips model initialization and index work. The loader downloads model files through WebKit, verifies each pinned checksum, then installs the complete set. Transfer progress, validation, installation and initialization are distinct; a completed transfer does not make search ready. Failures and account contention leave the download retry available. If a complete installed set fails a checksum, Xaga blocks normal startup. If it can acquire the account resource right, it rechecks the file and removes it if it is still invalid.",
        ],
        example:
          "Someone changes an installed model file. Its hash no longer matches the manifest. Xaga refuses to load it and reports whether it could remove the file. After removal, the next launch offers the ordinary missing-model flow.",
        questions: [
          {
            prompt:
              "A model file’s hash matches the manifest. What does that establish?",
            answers: [
              {
                text: "The file matches the expected bytes, assuming the manifest and Xaga binary are trusted.",
                feedback:
                  "The comparison checks identity with the chosen artifact, not whether it is harmless.",
                correct: true,
              },
              {
                text: "The model’s publisher has been proven harmless.",
                feedback:
                  "A hash comparison cannot establish intent or safety.",
                correct: false,
              },
              {
                text: "Every future version of that model has been approved.",
                feedback:
                  "A new artifact needs its own expected hashes and review.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "An installed model file fails verification. How should Xaga respond?",
            answers: [
              {
                text: "Block normal startup and recheck the file under the account resource right before removing it.",
                feedback:
                  "The recheck preserves a valid concurrent replacement. A missing file on the next launch requires a separate download choice.",
                correct: true,
              },
              {
                text: "Delete the files and silently download replacements.",
                feedback:
                  "A replacement download requires confirmation. Xaga removes only a file that still fails verification under the account resource right.",
                correct: false,
              },
              {
                text: "Accept the file if it still produces a vector.",
                feedback:
                  "Producing output does not replace the integrity check.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Embedding trust chain and runtime failure",
            path: "../architecture/security/embedding_model_trust.md",
          },
          {
            title: "Model verification implementation",
            path: "../../crates/xaga-core/src/embeddings/model.rs",
          },
          {
            title: "Embedding startup UI",
            path: "../../src/providers/EmbeddingStartupProvider.tsx",
          },
        ],
      },
      {
        id: "release-integrity",
        level: "Advanced",
        title: "Trace a release and assess its build inputs",
        objective:
          "Use release records to identify shipped bytes, trace their build, and scope a suspected supply-chain incident.",
        paragraphs: [
          "Start with the published `release.json`. Compare the download’s SHA-256 hash with the manifest, then use the recorded commit and run attempt to find the tagged source and build logs. While the retained CI package is available, compare its bytes with the published download.",
          "Package lockfiles identify intended dependencies. Build tools, install hooks, Cargo build scripts, CI actions, and restored caches can also affect shipped bytes. Use the run records to identify the tools and inputs the build actually used, and record gaps that limit your conclusions. Matching hashes establish byte identity. The v0.18.1 app’s ad hoc signature checks its seal and provides no independent publisher identity.",
          "If a build input is suspected, compare its exact version and digest across release records, including release candidates and build-only tools. Preserve evidence before it expires. If the release account may be compromised, use independently verified inputs and a clean build environment. The draft runbook proposes authenticating the replacement through a channel users already trust.",
        ],
        example:
          "The v0.18.1 DMG matches both the published manifest and the retained build package. The build log identifies the toolchain used, while the manifest links the package to the exact build attempt. Use those records together when reviewing a report about a build dependency.",
        questions: [
          {
            prompt:
              "The published DMG and the retained CI package match byte for byte. What does that establish?",
            answers: [
              {
                text: "The two copies contain the same bytes.",
                feedback:
                  "The comparison identifies the distributed output. Assess the build inputs and their trust separately.",
                correct: true,
              },
              {
                text: "Every dependency used in the build was safe.",
                feedback:
                  "A build can produce matching copies even when one of its inputs is compromised.",
                correct: false,
              },
              {
                text: "An Apple Developer ID identifies the publisher.",
                feedback:
                  "Byte comparison does not authenticate a publisher. This release used an ad hoc signature.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "A credible report names the digest of a suspect build-only npm package. How do you start scoping affected releases?",
            answers: [
              {
                text: "Compare the digest and package version in tagged lockfiles, then check the available build records.",
                feedback:
                  "This identifies builds that may have consumed the suspect bytes and helps you record gaps in the evidence.",
                correct: true,
              },
              {
                text: "Search only the installed application for the package.",
                feedback:
                  "Build-only packages can alter the shipped bytes without appearing in the application bundle.",
                correct: false,
              },
              {
                text: "Clear releases whose download hashes match their manifests.",
                feedback:
                  "A matching download can still come from a build that used the suspect package.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Draft release supply chain incident runbook",
            path: "../development/release_supply_chain_incident_runbook.md",
          },
          {
            title: "Shared release pipeline",
            path: "../../.github/workflows/release-pipeline.yml",
          },
        ],
      },
      {
        id: "scale-review",
        level: "Advanced",
        title: "Check large operations as well as individual edits",
        objective:
          "Review large operations for bounded batches, safe retries, and evidence at the intended library size.",
        paragraphs: [
          "Xaga is designed for libraries containing millions of articles. A loop that works for one edit may create excessive database fragments or memory use when it runs during bulk import or recovery. Review both the individual change and the large operation that uses the same code.",
          "Batches and checkpoints limit the work retained for retry. They do not prove a limit on the whole process’s memory: parsing, caches, and the database engine allocate memory too. An index can find matches efficiently while returning millions of matches still costs time and space.",
          "For a change that writes data, trace the source files, locks, per-file queues, priority, and order of saves. Test interruption and retry, including older queued work arriving after newer changes. Record untested assumptions and their code locations instead of presenting them as measured results.",
        ],
        example:
          "For an operation changing many articles, specify the batch size, what is saved before each write, how retry works after each interruption, and how older queued work avoids overwriting newer data. Test those interruptions rather than checking only successful completion.",
        questions: [
          {
            prompt:
              "An operation retains at most 1,024 candidate article IDs at once. What can you conclude about memory?",
            answers: [
              {
                text: "That list is bounded; the rest of the process needs separate measurement.",
                feedback:
                  "Parsing, the database engine, caches, and other data can allocate additional memory.",
                correct: true,
              },
              {
                text: "The whole process has a proven fixed memory ceiling.",
                feedback:
                  "A limit on one list is not a limit on every allocation.",
                correct: false,
              },
              {
                text: "No interruption tests are needed.",
                feedback:
                  "Batch size does not establish correct saving and retry order.",
                correct: false,
              },
            ],
          },
          {
            prompt:
              "How can you verify recovery for an operation that commits several writes?",
            answers: [
              {
                text: "Interrupt it between writes, retry it, and compare saved files with the recovered database.",
                feedback:
                  "That exercises the partial states the implementation must handle.",
                correct: true,
              },
              {
                text: "Only check the success notification after an uninterrupted run.",
                feedback: "That does not test interruption or retry.",
                correct: false,
              },
              {
                text: "Time one article and assume the same rate for two million.",
                feedback:
                  "That neither tests recovery nor establishes performance at the target size.",
                correct: false,
              },
            ],
          },
        ],
        references: [
          {
            title: "Design-scale evidence",
            path: "../architecture/runtime/design_scale.md",
          },
          {
            title: "Crash consistency",
            path: "../architecture/runtime/crash_consistency.md",
          },
          {
            title: "Code visibility",
            path: "../conventions/code/visibility.md",
          },
          {
            title: "Library path ownership and shared resolution",
            path: "../architecture/library/library_layout.md#entry-location-contract",
          },
          {
            title: "Development checks",
            path: "../development/release_cycle.md#development-and-local-builds",
          },
        ],
      },
    ],
  },
};
