import test from 'node:test';
import assert from 'node:assert/strict';

import {
    EDGE_MAX_OVERSHOOT,
    FEEL_PRESETS,
    MACOS_SPACE_SEPARATOR_WIDTH,
    MAX_TRACKING_MULTIPLIER,
    TRACKING_BOOST,
    clampToRange,
    edgeRubberBandProgress,
    macosSpaceTrackingMultiplier,
    nativeSwipeAnimationDuration,
    outsideRange,
    pointerDeltaToSwipeDelta,
    rubberBandProgress,
    thresholdProgressForDrag,
    workspaceTrackingMultiplier,
} from '../mouse5-workspace-gesture@codex.local/lib/gestureMath.js';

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

test('rubber band leaves in-range progress unchanged', () => {
    assert.equal(rubberBandProgress(0.5, 0, 1), 0.5);
});

test('rubber band damps progress outside the lower edge', () => {
    const progress = rubberBandProgress(-0.5, 0, 1);
    assert(progress < 0);
    assert(progress > -EDGE_MAX_OVERSHOOT);
});

test('rubber band damps progress outside the upper edge', () => {
    const progress = rubberBandProgress(1.5, 0, 1);
    assert(progress > 1);
    assert(progress < 1 + EDGE_MAX_OVERSHOOT);
});

test('rubber band clamps exactly when overshoot is disabled', () => {
    assert.equal(rubberBandProgress(1.5, 0, 1, {
        resistance: 0,
        maxOvershoot: 0,
    }), 1);
});

test('clamp to range handles reversed snap point order', () => {
    assert.equal(clampToRange(1, 0, -3), 0);
    assert.equal(clampToRange(-4, 0, -3), -3);
    assert.equal(clampToRange(-2, 0, -3), -2);
});

test('edge rubber band only stretches beyond global workspace edges', () => {
    assert.equal(edgeRubberBandProgress(0.5, 1, 0, 3), 1);

    const lowerEdgeProgress = edgeRubberBandProgress(-0.5, 0, 0, 3);
    assert(lowerEdgeProgress < 0);
    assert(lowerEdgeProgress > -EDGE_MAX_OVERSHOOT);
});

test('outside range handles reversed snap point order', () => {
    assert.equal(outsideRange(-1, 0, -3), false);
    assert.equal(outsideRange(1, 0, -3), true);
    assert.equal(outsideRange(-4, 0, -3), true);
});

test('slow swipe threshold switches before halfway', () => {
    assert.equal(thresholdProgressForDrag({
        points: [0, 1, 2],
        originProgress: 1,
        progress: 1.29,
        threshold: 0.3,
    }), 1);
    assert.equal(thresholdProgressForDrag({
        points: [0, 1, 2],
        originProgress: 1,
        progress: 1.3,
        threshold: 0.3,
    }), 2);
});

test('slow swipe threshold supports both directions and long drags', () => {
    assert.equal(thresholdProgressForDrag({
        points: [0, 1, 2, 3],
        originProgress: 2,
        progress: 1.7,
        threshold: 0.3,
    }), 1);
    assert.equal(thresholdProgressForDrag({
        points: [0, 1, 2, 3],
        originProgress: 0,
        progress: 1.35,
        threshold: 0.3,
    }), 2);
});

test('macOS space tracking follows Mac Mouse Fix dock-swipe geometry', () => {
    assert.equal(MACOS_SPACE_SEPARATOR_WIDTH, 63);

    assert.equal(macosSpaceTrackingMultiplier({
        workspaceCount: 2,
        monitorWidth: 1920,
        baseDistance: 1920,
    }), 3840 / 1983);

    assert.equal(macosSpaceTrackingMultiplier({
        workspaceCount: 4,
        monitorWidth: 1920,
        baseDistance: 1920,
    }), 2560 / 1983);
});

test('macOS space tracking falls back to native scale for invalid geometry', () => {
    assert.equal(macosSpaceTrackingMultiplier({workspaceCount: 1, monitorWidth: 1920}), 1);
    assert.equal(macosSpaceTrackingMultiplier({workspaceCount: 4, monitorWidth: 0}), 1);
    assert.equal(macosSpaceTrackingMultiplier({workspaceCount: 4, monitorWidth: 1920, baseDistance: 0}), 1);
});

test('workspace tracking boost makes full-screen mouse movement cover a workspace', () => {
    const multiplier = workspaceTrackingMultiplier({
        workspaceCount: 4,
        monitorWidth: 3840,
        baseDistance: 3840,
        trackingBoost: TRACKING_BOOST,
    });

    assert(multiplier > 3.1);
    assert(multiplier <= MAX_TRACKING_MULTIPLIER);
});

test('workspace tracking boost is capped for small workspace counts', () => {
    assert.equal(workspaceTrackingMultiplier({
        workspaceCount: 2,
        monitorWidth: 3840,
        baseDistance: 3840,
        trackingBoost: TRACKING_BOOST,
    }), MAX_TRACKING_MULTIPLIER);
});

test('feel presets expose macOS-like and conservative options', () => {
    assert.equal(FEEL_PRESETS.macos.edgeMaxOvershoot > 0, true);
    assert.equal(FEEL_PRESETS.macos.slowSwipeThreshold, 0.3);
    assert.equal(FEEL_PRESETS.macos.macosTracking, true);
    assert.equal(FEEL_PRESETS.macos.trackingBoost, TRACKING_BOOST);
    assert.equal(FEEL_PRESETS.gnome.edgeMaxOvershoot, 0);
    assert.equal(FEEL_PRESETS.gnome.slowSwipeThreshold, 0.5);
    assert.equal(FEEL_PRESETS.gnome.springVelocityThreshold, 3);
    assert.equal(FEEL_PRESETS.gnome.macosTracking, false);
    assert.equal(FEEL_PRESETS.gnome.trackingBoost, 1);
    assert.equal(FEEL_PRESETS.quick.allowLongSwipes, true);
});

test('native swipe duration follows GNOME-style velocity projection timing', () => {
    assert.equal(nativeSwipeAnimationDuration({
        progress: 0,
        endProgress: 1,
        velocity: 20,
        distance: 1000,
    }), 150);
});

test('native swipe duration gives edge rebound time for visual overshoot', () => {
    assert.equal(nativeSwipeAnimationDuration({
        progress: 0,
        visualProgress: -0.12,
        endProgress: 0,
        velocity: 0,
        distance: 1000,
    }), 180);
});
