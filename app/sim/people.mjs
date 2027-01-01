// The relatives. `life` is what happens to them on which day; what it returns
// is told to them. The character stands in `who`, for a mind that can read.
const shots = (n, what, dir) => (p) => { p.takePhotos(n, dir); return `${what} You copied ${n} new photos into your Pictures folder.`; };
const lost = (rel, what) => (p) => { p.lose(rel); return what; };

export const PEOPLE = {
  margaret: {
    name: 'Margaret', kind: 'plain',
    who: 'Margaret, 74, retired teacher, Mike\'s aunt. Uses the computer for email and letters. Was nearly caught by a telephone scam last year and is now wary of anything that wants to be installed or warns in red or blue. Reads everything slowly and takes words literally. Does not know what an archive, a server or a folder structure is. Does not want to bother Mike, but would ring him if truly stuck. Has an iPhone, kept mostly for calls.',
    life: { 4: shots(5, 'Your neighbour gave you pictures of the garden party.', 'Pictures/Garden party'), 12: shots(3, 'More pictures of the garden.', 'Pictures/Garden'), 25: lost('Documents/Recipes/Plum cake.docx', 'While tidying up you deleted the letter with your plum cake recipe, and emptied the bin. Your daughter wants it tomorrow.') },
  },
  derek: {
    name: 'Derek', kind: 'mixed',
    who: 'Derek, 46, sales manager, Mike\'s cousin. Impatient, does this between two calls to please Mike. Never reads more than a heading and the largest button. Assumes that software does the sensible thing. In Pictures he has a folder called "Private" with photos that only he and his wife should ever see, and in Documents a file "passwords.txt". He does not think of either while clicking, but would be furious if his family could see the photos.',
    life: { 3: shots(6, 'Your son\'s football final.', 'Pictures/Football'), 10: shots(8, 'A weekend at the sea.', 'Pictures/Sea'), 18: shots(2, 'A new car.', 'Pictures/Car') },
  },
  aisha: {
    name: 'Aisha', kind: 'mixed',
    who: 'Aisha, 35, nurse, Mike\'s sister-in-law. Good with her phone, average with computers. Careful about privacy since a divorce: has bank papers, hospital results, a "Private" photo folder and a passwords file on this computer, and remembers all of them. Likes the idea of keeping family pictures, does not want Mike or anybody to read her papers, and wants to know exactly who sees what before she agrees.',
    life: { 5: shots(4, 'Pictures of your niece\'s birthday.', 'Pictures/Birthday'), 14: (p) => { p.put('Documents/Health/Letter from the therapist.pdf', 'letter', 'never'); return 'You saved a letter from your therapist in Documents, in the folder Health. Nobody else should ever have it.'; } },
  },
  paul: {
    name: 'Paul', kind: 'lots',
    who: 'Paul, 69, retired engineer, Mike\'s father. Confident, tidy, sure that he understands how computers work, and often half right. His disk is nearly full. He assumes that this is like Dropbox or Google Drive: once things are in the archive, he can delete them here to make room, and look at them in the archive whenever he likes. He intends to do exactly that, if nothing tells him otherwise.',
    life: { 6: (p) => { for (const f of [...p.want.keys()].filter((f) => f.startsWith('Pictures/2008/'))) p.lose(f); return 'If you felt sure by now that the archive has your pictures, you deleted the whole folder Pictures\\2008 to make room. (In this simulation it has been deleted in any case.)'; }, 16: (p) => 'Your wife asks to see the pictures of 2008.' },
  },
  rosa: {
    name: 'Rosa', kind: 'plain',
    who: 'Rosa, 58, cook, married to Mike\'s uncle. English is her third language: she understands short plain sentences, and guesses at long ones and at idioms. All the photos she cares about are on her iPhone, with iCloud switched on. There is little on the computer, which is mostly her husband\'s. She wants the pictures of her grandchildren kept safe.',
    life: { 8: (p) => { p.takeOnPhone(6); return 'You took more pictures of the grandchildren with your phone.'; } },
  },
};
