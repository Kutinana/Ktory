'use strict';

const assert = require('node:assert/strict');
const path = require('node:path');
const test = require('node:test');
const { pathToFileURL } = require('node:url');

const wasmJsUrl = pathToFileURL(path.resolve(__dirname, '../../packages/ktory-wasm/ktory-wasm.js'));

function makeReply(overrides = {}) {
  return {
    outputEvents: [],
    deliveryEvents: [],
    clockResetRequests: [],
    presentationEvents: [],
    hasPendingDisplayLifetime: false,
    recentTags: [],
    recentLaneTags: [],
    diagnostics: [],
    snapshot: null,
    scriptChanged: false,
    ...overrides,
  };
}

test('SessionChanges with frozenViews: true freezes incoming deltas, preserves identity, and shallow-copies lanes for timing', async () => {
  const { SessionChanges } = await import(wasmJsUrl);
  const changes = new SessionChanges({ frozenViews: true });

  const initialPayload = {
    stepId: 's1:1',
    presentationId: 1,
    stepType: 0,
    lineNumber: 1,
    text: { primary: { content: 'Hello', segments: [{ kind: 'text', content: 'Hello' }] }, secondary: null },
    tags: [{ name: 'cue', positionalArgs: [1], namedArgs: {} }],
  };
  const initialMain = {
    laneId: 'root',
    laneName: 'root',
    isMain: true,
    token: { sessionId: 's1', presentationId: 1 },
    status: 1,
    autoPolicy: null,
    requiresInput: true,
  };
  const auxLane = {
    laneId: 'track-1',
    laneName: 'aside',
    isMain: false,
    token: { sessionId: 's1', presentationId: 2 },
    status: 1,
    payload: { stepId: 's1:2', presentationId: 2, content: 'Aside' },
    choice: null,
    autoPolicy: null,
    requiresInput: false,
  };

  const turn1 = changes.apply(makeReply({
    timing: { phase: 'printing', elapsed: 0, fastForwardLockRemaining: null },
    recentTags: [{ name: 'cue', positionalArgs: [1], namedArgs: {} }],
    diagnostics: [{ kind: 1, message: 'note', lineNumber: 1 }],
    changes: {
      revision: 1,
      reset: true,
      fields: {
        status: 'SuspendedAtBeat',
        sessionId: 's1',
        presentationId: 1,
        payload: initialPayload,
        choice: null,
        main: initialMain,
        requestedLanguage: 'en',
        defaultLanguage: 'en',
        secondaryLanguage: null,
        evaluationRequests: [],
        pendingClockGates: [],
        clocks: [{ clockId: 1, name: 'timer', position: 0 }],
        callStackDepth: 0,
        autoPolicy: null,
      },
      visitedAdded: ['opt-1'],
      slots: [[0, true], [1, auxLane]],
    },
  }));

  // Deeply frozen on arrival
  assert.equal(Object.isFrozen(turn1.payload), true);
  assert.equal(Object.isFrozen(turn1.payload.text.primary.segments[0]), true);
  assert.equal(Object.isFrozen(turn1.clocks), true);
  assert.equal(Object.isFrozen(turn1.clocks[0]), true);
  assert.equal(Object.isFrozen(turn1.recentTags), true);
  assert.equal(Object.isFrozen(turn1.recentTags[0]), true);
  assert.equal(Object.isFrozen(turn1.diagnostics), true);

  // Strict-mode mutation throws on frozen objects
  assert.throws(() => { turn1.payload.text.primary.content = 'mutated'; }, TypeError);
  assert.throws(() => { turn1.recentTags[0].name = 'mutated'; }, TypeError);

  // Per-turn timing attached via shallow lane wrapper copy without mutating cached lanes
  const active1 = turn1.activePresentations;
  const retained1 = turn1.retainedPresentations;
  assert.equal(Object.isFrozen(active1), true);
  assert.equal(Object.isFrozen(active1[0]), true);
  assert.equal(Object.isFrozen(active1[0].timing), true);
  assert.equal(Object.isFrozen(retained1), true);
  assert.equal(Object.isFrozen(retained1[0]), true);
  assert.equal(Object.isFrozen(turn1.visitedItems), true);
  assert.equal(active1.length, 1);
  assert.equal(active1[0].timing.phase, 'printing');
  assert.equal(active1[0].timing.fastForwardLockRemaining, Infinity);
  assert.equal(active1[0].payload, turn1.payload);
  assert.equal(retained1.length, 2);
  assert.equal(retained1[0].payload, turn1.payload);
  assert.equal(retained1[0].timing.phase, 'printing');
  assert.equal(retained1[1].timing, null);
  assert.equal(Object.isFrozen(retained1[1].payload), true);

  // Turn 2: idle tick with updated timing only, zero structuredClone calls
  const origStructuredClone = globalThis.structuredClone;
  let cloneCalls = 0;
  globalThis.structuredClone = (...args) => {
    cloneCalls++;
    return origStructuredClone(...args);
  };
  let turn2;
  try {
    turn2 = changes.apply(makeReply({
      timing: { phase: 'holding', elapsed: 0.5, fastForwardLockRemaining: 0.2 },
      changes: {
        revision: 2,
        reset: false,
        fields: {},
        visitedAdded: [],
        slots: [],
      },
    }));

    // Read all fields including lanes on turn 2
    assert.equal(turn2.payload, turn1.payload);
    assert.equal(turn2.clocks, turn1.clocks);
    assert.equal(turn2.pendingClockGates, turn1.pendingClockGates);
    assert.equal(turn2.evaluationRequests, turn1.evaluationRequests);
    assert.equal(turn2.recentTags, turn1.recentTags);
    assert.equal(turn2.recentLaneTags, turn1.recentLaneTags);
    assert.equal(turn2.diagnostics, turn1.diagnostics);

    const active2 = turn2.activePresentations;
    const retained2 = turn2.retainedPresentations;
    assert.equal(active2[0].payload, turn1.payload);
    assert.equal(active2[0].timing.phase, 'holding');
    assert.equal(active2[0].timing.fastForwardLockRemaining, 0.2);
    assert.equal(retained2[0].payload, turn1.payload);
    assert.equal(retained2[0].timing.phase, 'holding');
    assert.equal(retained2[1].payload, retained1[1].payload);
    assert.equal(retained2[1].timing, null);

    // Zero structuredClone calls during frozen reads
    assert.equal(cloneCalls, 0);
  } finally {
    globalThis.structuredClone = origStructuredClone;
  }

  // Turn-to-turn isolation: turn 1 still describes its own turn after turn 2 & turn 3
  assert.equal(turn1.activePresentations[0].timing.phase, 'printing');
  assert.equal(turn1.retainedPresentations[0].timing.phase, 'printing');

  const turn3 = changes.apply(makeReply({
    timing: { phase: 'holding', elapsed: 1.0, fastForwardLockRemaining: 0 },
    recentTags: [{ name: 'second', positionalArgs: [], namedArgs: {} }],
    changes: {
      revision: 3,
      reset: false,
      fields: {
        presentationId: 3,
        payload: { stepId: 's1:3', presentationId: 3, content: 'Next' },
        main: { ...initialMain, token: { sessionId: 's1', presentationId: 3 } },
      },
      visitedAdded: ['opt-2'],
      slots: [[0, true]],
    },
  }));

  assert.equal(turn1.presentationId, 1);
  assert.equal(turn1.payload.presentationId, 1);
  assert.equal(turn1.recentTags.length, 1);
  assert.deepEqual(turn1.visitedItems, ['opt-1']);
  assert.equal(turn3.presentationId, 3);
  assert.equal(turn3.payload.presentationId, 3);
  assert.equal(turn3.recentTags.length, 2);
  assert.equal(turn3.clocks, turn1.clocks);
  assert.deepEqual(turn3.visitedItems, ['opt-1', 'opt-2']);
});

test('SessionChanges defaults to mutable, isolated snapshots across turns', async () => {
  const { SessionChanges } = await import(wasmJsUrl);
  const changes = new SessionChanges();

  const turn1 = changes.apply(makeReply({
    recentTags: [{ name: 'cue', positionalArgs: [1], namedArgs: {} }],
    changes: {
      revision: 1,
      reset: true,
      fields: {
        status: 'SuspendedAtBeat',
        sessionId: 's1',
        presentationId: 1,
        payload: { stepId: 's1:1', presentationId: 1, text: { primary: { content: 'Original' } } },
        choice: null,
        main: {
          laneId: 'root',
          laneName: 'root',
          isMain: true,
          token: { sessionId: 's1', presentationId: 1 },
          status: 1,
          autoPolicy: null,
          requiresInput: true,
        },
        requestedLanguage: 'en',
        defaultLanguage: 'en',
        secondaryLanguage: null,
        evaluationRequests: [],
        pendingClockGates: [],
        clocks: [{ clockId: 1, name: 'timer', position: 0 }],
        callStackDepth: 0,
        autoPolicy: null,
      },
      visitedAdded: ['opt-1'],
      slots: [[0, true]],
    },
  }));

  assert.equal(Object.isFrozen(turn1.payload), false);
  assert.equal(Object.isFrozen(turn1.recentTags), false);
  assert.equal(Object.isFrozen(turn1.clocks), false);
  assert.equal(Object.isFrozen(turn1.visitedItems), false);
  turn1.payload.text.primary.content = 'Mutated';
  turn1.recentTags.splice(0);
  turn1.clocks.splice(0);
  turn1.visitedItems.push('mutated');
  assert.equal(turn1.payload.text.primary.content, 'Mutated');
  assert.deepEqual(turn1.recentTags, []);
  assert.deepEqual(turn1.clocks, []);

  const turn2 = changes.apply(makeReply({
    changes: {
      revision: 2,
      reset: false,
      fields: {},
      visitedAdded: [],
      slots: [],
    },
  }));

  assert.notEqual(turn2.payload, turn1.payload);
  assert.equal(turn2.payload.text.primary.content, 'Original');
  assert.equal(turn2.recentTags.length, 1);
  assert.equal(turn2.recentTags[0].name, 'cue');
  assert.equal(turn2.clocks.length, 1);
  assert.equal(turn2.clocks[0].name, 'timer');
  assert.deepEqual(turn2.visitedItems, ['opt-1']);
});
