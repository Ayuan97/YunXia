import type { Node as ProseMirrorNode } from '@tiptap/pm/model';

export interface DocFindMatch {
  from: number;
  to: number;
}

export function findDocTextMatches(doc: ProseMirrorNode, query: string): DocFindMatch[] {
  const q = query.trim();
  if (!q) return [];
  const lowerQuery = q.toLowerCase();
  const qLen = lowerQuery.length;
  const matches: DocFindMatch[] = [];

  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;

    const runs: Array<{ start: number; end: number; docPos: number }> = [];
    let blockText = '';
    node.forEach((child, offset) => {
      if (child.isText && child.text) {
        const start = blockText.length;
        blockText += child.text;
        runs.push({ start, end: blockText.length, docPos: pos + 1 + offset });
      } else if (child.type.name === 'hardBreak') {
        blockText += '\n';
      } else if (child.isLeaf) {
        blockText += '\uFFFC';
      }
    });

    if (!blockText || runs.length === 0) return false;

    const lowerBlock = blockText.toLowerCase();
    const mapOffsetToDocPos = (idx: number, isEnd: boolean): number | null => {
      for (const run of runs) {
        if (isEnd ? idx > run.start && idx <= run.end : idx >= run.start && idx < run.end) {
          return run.docPos + (idx - run.start);
        }
      }
      return null;
    };

    let searchFrom = 0;
    while (searchFrom <= lowerBlock.length - qLen) {
      const idx = lowerBlock.indexOf(lowerQuery, searchFrom);
      if (idx < 0) break;
      const from = mapOffsetToDocPos(idx, false);
      const to = mapOffsetToDocPos(idx + qLen, true);
      if (from !== null && to !== null && to > from) {
        matches.push({ from, to });
      }
      searchFrom = idx + qLen;
    }

    return false;
  });

  return matches;
}
