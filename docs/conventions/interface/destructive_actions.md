# Destructive actions

This guide covers the verbs Xaga uses when something goes away or is replaced, when
it asks first, and how it asks. **Apple** marks a rule from the
[Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines/alerts).
**Xaga** marks our own rule, where Apple's guidelines are silent or its apps differ.

## Verbs (Xaga)

Choose the verb by what the action destroys.

| Verb          | Meaning                                                                                                             | Example                                                     |
| ------------- | ------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| Delete        | Destroys a record. Afterward, the user cannot find it anywhere in Xaga.                                             | **Delete Feed…**                                            |
| Remove        | Takes something out of a place and destroys nothing else. The label or context says where.                          | **Remove from Favorites**                                   |
| Move          | Puts something in a destination that the label or the next step names.                                              | **Move to…**                                                |
| Move to Trash | A move that **Restore** reverses. It stages an article to be deleted.                                               | **Move to Trash**                                           |
| Empty Trash   | Deletes everything in Trash.                                                                                        | **Empty Trash…**                                            |
| Clear         | Empties a list, a field, or a store of saved data, which itself stays. A filtered list is emptied of what it shows. | **Clear History…**, **Clear All Imported…**, **Clear Tags** |
| Merge         | Combines two records into one. Which of them each item had is lost.                                                 | **Merge**                                                   |
| Update        | Replaces saved content with a newer version.                                                                        | **Update**                                                  |

- A folder and a Smart Folder exist only in Favorites, so taking one out deletes it.
- Removing a favorite whose target is gone is still Remove. The action destroys
  only the favorite.
- A highlight and a bookmark are records, so they are deleted. Preview says “Remove
  Highlight”; Xaga keeps one meaning for each verb instead.
- Clear does not say whether anything is deleted, so an alert must. **Clear History…**
  deletes the saved visits and keeps the articles. **Clear All Imported…** takes articles
  out of a list and deletes none. **Clear Tags** empties a selection.
- Name the kind of record in the label: **Delete Topic…**, not **Delete**.

## Ellipsis

A confirmation is another step, so a command that always asks first ends with an
ellipsis, as in Finder's **Empty Trash…**. The button that completes the action does
not. See [Ellipses](../writing/writing_style.md#ellipses) for the general rule.

## When to ask

- **Apple:** ask before an uncommon destructive action that cannot be undone. Do not
  ask before a common action that can be.
- **Xaga:** deleting a Feed, Topic, Tag, folder, or Smart Folder, and emptying Trash,
  always asks in an alert. So do clearing a list or saved data, merging Tags, and
  replacing a saved article with the page from a website window the user closed. Remove,
  Move, and Move to Trash act immediately, and so does clearing a field or a selection.
- **Xaga:** removing a website from **Keep website sessions** asks, because it also
  deletes the website's cookies and site data.
- **Xaga:** a highlight or bookmark is deleted often, so its palette asks in place:
  the trash can shows a second button that deletes. The button says **Delete
  Highlight and Comment** when a comment goes with the highlight. Deleting a
  bookmark keeps the article's comment.
- **Xaga:** **Reload this page** replaces the saved article without asking, because
  the user asked for the new version.

## The alert

Use `DeleteAlert` (`src/components/dialogs/DeleteAlert.tsx`) to delete a record. The
alerts for Clear, Merge, and Update follow the same rules.

- The title of a `DeleteAlert` names the record: “Delete the folder “Work”?”
- The text says what is lost, what stays, any other effect, and that the action cannot
  be undone. The alert that deletes a Feed says that its list of items goes too,
  because adding the Feed again restores only what the publisher still offers.
- **Xaga:** say “deleted” only for what the user cannot get back anywhere in Xaga, and
  “removed” for what only leaves a place. Do not explain “clear” with “clear”.
- **Apple:** the buttons are **Cancel** and a specific verb, such as **Delete
  Folder**, and never **OK**.
- **Apple:** the button is not red, because the user already chose to delete. Red in
  an alert is for a destructive action the user did not choose.
- **Xaga:** no button is the default, so Return does not confirm. The button that
  confirms never has the `primary` variant. Apple accepts
  Return for Empty Trash, but also advises having no default button when people
  should read the alert first.

The button that opens the alert has the `destructive` variant when the action deletes
something. **Clear All Imported…** deletes nothing and is `normal`.
