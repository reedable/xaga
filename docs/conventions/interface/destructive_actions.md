# Destructive actions

This guide covers the verbs Xaga uses when something goes away, when it asks
first, and how it asks. **Apple** marks a rule from the
[Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines/alerts).
**Xaga** marks our own rule, where Apple's guidelines are silent or its apps differ.

## Verbs (Xaga)

Choose the verb by what the action destroys.

| Verb          | Meaning                                                                                    | Example                   |
| ------------- | ------------------------------------------------------------------------------------------ | ------------------------- |
| Delete        | Destroys a record. Afterward, the user cannot find it anywhere in Xaga.                    | **Delete Feed…**          |
| Remove        | Takes something out of a place and destroys nothing else. The label or context says where. | **Remove from Favorites** |
| Move          | Puts something in a destination that the label or the next step names.                     | **Move to…**              |
| Move to Trash | A move that **Restore** reverses. It stages an article to be deleted.                      | **Move to Trash**         |
| Empty Trash   | Deletes everything in Trash.                                                               | **Empty Trash…**          |

- A folder and a Smart Folder exist only in Favorites, so taking one out deletes it.
- Removing a favorite whose target is gone is still Remove. The action destroys
  only the favorite.
- A highlight and a bookmark are records, so they are deleted. Preview says “Remove
  Highlight”; Xaga keeps one meaning for each verb instead.
- Name the kind of record in the label: **Delete Topic…**, not **Delete**.

## Ellipsis

- **Apple:** a label ends with an ellipsis when the action needs more information or
  another choice before it can complete. An immediate action has none.
- **Xaga:** a confirmation counts as another choice, as in Finder's **Empty
  Trash…**. The button that completes the action has no ellipsis.

## When to ask

- **Apple:** ask before an uncommon destructive action that cannot be undone. Do not
  ask before a common action that can be.
- **Xaga:** deleting a Feed, Topic, Tag, folder, or Smart Folder, and emptying Trash,
  always asks in an alert. Remove, Move, and Move to Trash act immediately.
- **Xaga:** a highlight or bookmark is deleted often, so its palette asks in place:
  the trash can shows a second button that deletes. The button says **Delete
  Highlight and Comment** when a comment goes with the highlight. Deleting a
  bookmark keeps the article's comment.

## The alert

Use `DeleteAlert` (`src/components/dialogs/DeleteAlert.tsx`) to delete a record.

- The title names the record: “Delete the folder “Work”?”
- The text says what stays, any other effect, and that the action cannot be undone.
- **Apple:** the buttons are **Cancel** and a specific verb, such as **Delete
  Folder**, and never **OK**.
- **Apple:** the button is not red, because the user already chose to delete. Red in
  an alert is for a destructive action the user did not choose.
- **Xaga:** no button is the default, so Return does not confirm. Apple accepts
  Return for Empty Trash, but also advises having no default button when people
  should read the alert first.

The button that opens the alert keeps the `destructive` variant.
