// The teleprompter's text model (ui/prompter-core.js): what is read, section titles, and where jumps land.
import test from 'node:test';
import assert from 'node:assert/strict';
import {parse, count, marks, jump, isCue, sections, clock} from '../ui/prompter-core.js';

const script = '# Hello\nGood morning everyone. Thanks for joining.\n\n## The plan\nWe ship on Friday!';
test('titles are shown but not read', () => {
  assert.deepEqual(parse(script), [{h: 'Hello'}, {p: [['Good', 'morning', 'everyone.'], ['Thanks', 'for', 'joining.']]}, {h: 'The plan'}, {p: [['We', 'ship', 'on', 'Friday!']]}]);
  assert.equal(count(script), 10);
  assert.equal(count('   '), 0);
  assert.equal(count('#\n# only titles'), 0);
});
test('jumps go to section titles, else sentences', () => {
  assert.deepEqual(marks(script), [0, 6]);
  assert.deepEqual(marks('One two. Three four five. Six.'), [0, 2, 5]);
  const m = [0, 6, 12];
  assert.equal(jump(m, 0, 1), 6);
  assert.equal(jump(m, 6, 1), 12);
  assert.equal(jump(m, 12, 1), null, 'nothing after the last');
  assert.equal(jump(m, 7, -1), 0, 'just past a title goes to the one before');
  assert.equal(jump(m, 9, -1), 6, 'well into a section goes to its start');
  assert.equal(jump(m, 1, -1), 0);
});

test('cues are shown, not read', () => {
  assert.ok(isCue('[pause]') && isCue('[breathe].') && !isCue('pause') && !isCue('[open'));
  assert.equal(count('One [pause] two. [smile] Three.'), 3);
  assert.deepEqual(marks('One [pause] two. [smile] Three.'), [0, 2]);
});

test('the sections list gives each title and the word it starts at', () => {
  assert.deepEqual(sections('# Open\nHello there friends.\n# Close\nBye now. [smile] Thanks.'), [{name: 'Open', at: 0}, {name: 'Close', at: 3}]);
  assert.deepEqual(sections('No titles here.'), []);
});

test('numbers and web addresses stay one word; a cue is one token', () => {
  assert.deepEqual(parse('Pi is 3.14 on sora.com. Yes.')[0].p, [['Pi', 'is', '3.14', 'on', 'sora.com.'], ['Yes.']]);
  assert.deepEqual(parse('Hello[pause] [take a breath] friends.')[0].p, [['Hello', '[pause]', '[take a breath]', 'friends.']]);
  assert.equal(count('Hello[pause] [take a breath] friends.'), 2);
});

test('pause and breathe hold before the next word, slow stretches its sentence', () => {
  const c = clock('One [pause] two. [slow] three four. five');
  assert.equal(+c.total.toFixed(2), +(1 + 5.2 + 1 + 1.4 + 1.4 + 1).toFixed(2));
  assert.equal(c.word(0.5), 0.5);
  assert.equal(c.word(3), 1, 'held at "two" while pausing');
  assert.equal(c.unit(1), 1, 'jumping to a word takes its pause with it');
  assert.equal(c.word(c.total), 5);
  assert.equal(+c.word(c.unit(2.5)).toFixed(2), 2.5);
  assert.equal(clock('').total, 0);
  assert.equal(clock('[smile] hi').total, 1);
});
