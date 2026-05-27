import test from 'node:test';
import assert from 'node:assert/strict';

import {
    DragDecision,
    appendSample,
    decideDrag,
    pointerDeltaToSwipeDelta,
    releaseProgressForDrag,
    trimSamples,
    velocityFromSamples,
} from '../mouse5-workspace-gesture@codex.local/lib/gestureMath.js';

test('movement stays pending below the drag threshold', () => {
    assert.deepEqual(decideDrag(10, 5, 16), {
        decision: DragDecision.PENDING,
        distance: Math.hypot(10, 5),
    });
});

test('horizontal movement starts a workspace drag after threshold', () => {
    assert.equal(decideDrag(-20, 4, 16).decision, DragDecision.START_HORIZONTAL);
});

test('vertical-dominant movement is ignored as a workspace drag', () => {
    assert.equal(decideDrag(8, 24, 16).decision, DragDecision.IGNORE_VERTICAL);
});

test('pointer delta maps left drag to next-workspace progress by default', () => {
    assert.equal(pointerDeltaToSwipeDelta(-25), 25);
    assert.equal(pointerDeltaToSwipeDelta(25), -25);
});

test('direction can be inverted and scaled', () => {
    assert.equal(pointerDeltaToSwipeDelta(-20, {
        invertDirection: true,
        sensitivity: 1.5,
    }), -30);
});

test('sample trimming keeps only the recent velocity window', () => {
    const samples = [
        {time: 0, value: 0},
        {time: 100, value: 10},
        {time: 240, value: 30},
    ];

    assert.deepEqual(trimSamples(samples, 240, 150), [
        {time: 100, value: 10},
        {time: 240, value: 30},
    ]);
});

test('appendSample trims older samples and velocity is pixels per ms', () => {
    let samples = [];
    samples = appendSample(samples, 0, 0, 150);
    samples = appendSample(samples, 100, 30, 150);
    samples = appendSample(samples, 180, 70, 150);

    assert.deepEqual(samples, [
        {time: 100, value: 30},
        {time: 180, value: 70},
    ]);
    assert.equal(velocityFromSamples(samples), 0.5);
});

test('slow release returns to the current workspace before halfway', () => {
    assert.equal(releaseProgressForDrag({
        points: [0, 1, 2],
        initialProgress: 1,
        progress: 1.49,
        velocity: 0,
    }), 1);
});

test('slow release switches to the nearest workspace after halfway', () => {
    assert.equal(releaseProgressForDrag({
        points: [0, 1, 2],
        initialProgress: 1,
        progress: 1.51,
        velocity: 0,
    }), 2);
});

test('slow release chooses the nearest snap point with non-unit spacing', () => {
    assert.equal(releaseProgressForDrag({
        points: [0, 2, 4],
        initialProgress: 2,
        progress: 3.1,
        velocity: 0,
    }), 4);
});

test('release can still use velocity before the nearest snap point changes', () => {
    assert.equal(releaseProgressForDrag({
        points: [0, 1, 2],
        initialProgress: 1,
        progress: 1.05,
        velocity: 0.5,
    }), 2);
});
