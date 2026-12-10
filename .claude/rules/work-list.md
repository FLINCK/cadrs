# The work lists stay true

`docs/work/<area>.md` lists what is outstanding in an area (`docs/work/README.md` has the index
and the shape of an entry).

- Before work in an area, read its list.
- The commit that finishes an entry deletes it; the commit that finds a gap, a refusal, a wrong
  result or a slowdown it does not fix adds an entry. Same commit, not a later one.
- An entry is a line to scan (what is outstanding and how to see it) and, under it, the spec the
  work needs: what is wanted, how done is checked, what is known, what is open.
- What is learned about an entry (a cause traced, a constraint, a decision from the person) goes
  into its spec in the commit that learned it; what was tried and dropped does not.
- A number that was measured again replaces the old one, with the new commit.
- A status given to the person comes from the list, and what the list lacks goes into it first.
- An agent's brief names the list's file, and its report says which entries it closed and added.
