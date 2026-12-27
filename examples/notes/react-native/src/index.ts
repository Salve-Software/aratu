import NotesScreen from './NativeNotesScreen';

export type Wish = { search?: string; picks?: boolean };

/** Opens the notes, and resolves with the title of the one that was chosen, or with null. */
export async function openNotes(wish: Wish = {}): Promise<string | null> {
  return (await NotesScreen.open(wish)) ?? null;
}
