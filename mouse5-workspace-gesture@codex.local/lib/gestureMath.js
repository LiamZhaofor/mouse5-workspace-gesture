export const DEFAULT_SENSITIVITY = 1.0;
export const MIN_ANIMATION_DURATION = 100;
export const MAX_ANIMATION_DURATION = 400;
export const DURATION_MULTIPLIER = 3;
export const ANIMATION_BASE_VELOCITY = 0.002;
export const EDGE_RESISTANCE = 0.34;
export const EDGE_MAX_OVERSHOOT = 0.16;
export const SLOW_SWIPE_THRESHOLD = 0.3;
export const SPRING_VELOCITY_THRESHOLD = 0.45;
export const SPRING_DISABLED_THRESHOLD = 3.0;
export const MACOS_SPACE_SEPARATOR_WIDTH = 63;
export const TRACKING_BOOST = 2.4;
export const MAX_TRACKING_MULTIPLIER = 3.2;

export const FEEL_PRESETS = Object.freeze({
    custom: Object.freeze({
        label: 'Custom',
    }),
    gnome: Object.freeze({
        label: 'GNOME Native',
        sensitivity: 1.0,
        edgeResistance: 0.0,
        edgeMaxOvershoot: 0.0,
        slowSwipeThreshold: 0.5,
        springVelocityThreshold: SPRING_DISABLED_THRESHOLD,
        macosTracking: false,
        trackingBoost: 1.0,
        allowLongSwipes: false,
    }),
    macos: Object.freeze({
        label: 'macOS-like',
        sensitivity: 1.0,
        edgeResistance: EDGE_RESISTANCE,
        edgeMaxOvershoot: EDGE_MAX_OVERSHOOT,
        slowSwipeThreshold: SLOW_SWIPE_THRESHOLD,
        springVelocityThreshold: SPRING_VELOCITY_THRESHOLD,
        macosTracking: true,
        trackingBoost: TRACKING_BOOST,
        allowLongSwipes: false,
    }),
    quick: Object.freeze({
        label: 'Quick',
        sensitivity: 1.15,
        edgeResistance: 0.46,
        edgeMaxOvershoot: 0.2,
        slowSwipeThreshold: 0.24,
        springVelocityThreshold: 0.32,
        macosTracking: true,
        trackingBoost: 3.0,
        allowLongSwipes: true,
    }),
    steady: Object.freeze({
        label: 'Steady',
        sensitivity: 0.85,
        edgeResistance: 0.24,
        edgeMaxOvershoot: 0.1,
        slowSwipeThreshold: 0.4,
        springVelocityThreshold: 0.7,
        macosTracking: true,
        trackingBoost: 1.8,
        allowLongSwipes: false,
    }),
});

function clamp(value, lower, upper) {
    return Math.min(Math.max(value, lower), upper);
}

export function clampToRange(value, lower, upper) {
    if (lower > upper)
        [lower, upper] = [upper, lower];

    return clamp(value, lower, upper);
}

export function outsideRange(value, lower, upper) {
    if (lower > upper)
        [lower, upper] = [upper, lower];

    return value < lower || value > upper;
}

export function pointerDeltaToSwipeDelta(pointerDx, {
    sensitivity = DEFAULT_SENSITIVITY,
    invertDirection = false,
} = {}) {
    const direction = invertDirection ? 1 : -1;
    return pointerDx * sensitivity * direction;
}

export function macosSpaceTrackingMultiplier({
    workspaceCount,
    monitorWidth,
    baseDistance = monitorWidth,
    separatorWidth = MACOS_SPACE_SEPARATOR_WIDTH,
} = {}) {
    if (!Number.isFinite(workspaceCount) || workspaceCount < 2)
        return 1;
    if (!Number.isFinite(monitorWidth) || monitorWidth <= 0)
        return 1;
    if (!Number.isFinite(baseDistance) || baseDistance <= 0)
        return 1;

    const count = Math.max(2, Math.floor(workspaceCount));
    const separator = Number.isFinite(separatorWidth) ? Math.max(0, separatorWidth) :
        MACOS_SPACE_SEPARATOR_WIDTH;
    const originOffsetForOneSpace = 1 + (1 / (count - 1));

    return baseDistance * originOffsetForOneSpace / (monitorWidth + separator);
}

export function workspaceTrackingMultiplier({
    workspaceCount,
    monitorWidth,
    baseDistance = monitorWidth,
    macosTracking = true,
    trackingBoost = TRACKING_BOOST,
    maxMultiplier = MAX_TRACKING_MULTIPLIER,
    separatorWidth = MACOS_SPACE_SEPARATOR_WIDTH,
} = {}) {
    const baseMultiplier = macosTracking ? macosSpaceTrackingMultiplier({
        workspaceCount,
        monitorWidth,
        baseDistance,
        separatorWidth,
    }) : 1;
    const boost = Number.isFinite(trackingBoost) && trackingBoost > 0 ?
        trackingBoost : 1;
    const multiplier = baseMultiplier * boost;

    if (!Number.isFinite(maxMultiplier) || maxMultiplier <= 0)
        return multiplier;

    return Math.min(multiplier, maxMultiplier);
}

export function rubberBandProgress(progress, lower, upper, {
    resistance = EDGE_RESISTANCE,
    maxOvershoot = EDGE_MAX_OVERSHOOT,
} = {}) {
    if (lower > upper)
        [lower, upper] = [upper, lower];

    if (progress >= lower && progress <= upper)
        return progress;

    if (resistance <= 0 || maxOvershoot <= 0)
        return clampToRange(progress, lower, upper);

    const edge = progress < lower ? lower : upper;
    const direction = progress < lower ? -1 : 1;
    const overflow = Math.abs(progress - edge);
    const dampedOverflow = maxOvershoot *
        (1 - Math.exp(-(overflow * resistance) / maxOvershoot));

    return edge + direction * dampedOverflow;
}

export function edgeRubberBandProgress(rawProgress, nativeProgress, lower, upper, options) {
    if (outsideRange(rawProgress, lower, upper))
        return rubberBandProgress(rawProgress, lower, upper, options);

    return nativeProgress;
}

export function thresholdProgressForDrag({
    points,
    originProgress,
    progress,
    threshold = SLOW_SWIPE_THRESHOLD,
}) {
    if (!points.length)
        return originProgress;

    threshold = clamp(threshold, 0, 1);

    const sortedPoints = [...points].sort((a, b) => a - b);
    const originIndex = sortedPoints.reduce((closestIndex, point, index) => {
        const currentDistance = Math.abs(point - originProgress);
        const closestDistance = Math.abs(sortedPoints[closestIndex] - originProgress);
        return currentDistance < closestDistance ? index : closestIndex;
    }, 0);

    if (progress === originProgress)
        return sortedPoints[originIndex];

    const direction = Math.sign(progress - originProgress);
    let selected = sortedPoints[originIndex];
    let previous = selected;

    if (direction > 0) {
        for (let index = originIndex + 1; index < sortedPoints.length; index++) {
            const target = sortedPoints[index];
            const boundary = previous + (target - previous) * threshold;
            if (progress < boundary)
                break;

            selected = target;
            previous = target;
        }
    } else {
        for (let index = originIndex - 1; index >= 0; index--) {
            const target = sortedPoints[index];
            const boundary = previous - (previous - target) * threshold;
            if (progress > boundary)
                break;

            selected = target;
            previous = target;
        }
    }

    return selected;
}

export function nativeSwipeAnimationDuration({
    progress,
    endProgress,
    velocity,
    distance,
    visualProgress = progress,
    minDuration = MIN_ANIMATION_DURATION,
    maxDuration = MAX_ANIMATION_DURATION,
    durationMultiplier = DURATION_MULTIPLIER,
    baseVelocity = ANIMATION_BASE_VELOCITY,
}) {
    const nativeDistance = Math.abs(progress - endProgress);
    const visualDistance = Math.abs(visualProgress - endProgress);

    if (nativeDistance === 0 && visualDistance === 0)
        return 0;

    let progressVelocity = velocity / distance;
    if ((endProgress - progress) * progressVelocity <= 0)
        progressVelocity = baseVelocity;

    const nPoints = Math.max(1, Math.ceil(nativeDistance));
    const durationCap = maxDuration * Math.log2(1 + nPoints);
    const measuredDistance = Math.max(nativeDistance, visualDistance);

    return clamp(
        Math.abs(measuredDistance / progressVelocity * durationMultiplier),
        minDuration,
        durationCap);
}

export function finiteOr(value, fallback) {
    return Number.isFinite(value) ? value : fallback;
}
