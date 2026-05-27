export const DEFAULT_BUTTON_NUMBER = 9;
export const DEFAULT_DRAG_THRESHOLD = 16;
export const DEFAULT_SENSITIVITY = 1.0;
export const EVENT_HISTORY_THRESHOLD_MS = 150;

export const DragDecision = Object.freeze({
    PENDING: 'pending',
    START_HORIZONTAL: 'start-horizontal',
    IGNORE_VERTICAL: 'ignore-vertical',
});

export function decideDrag(totalDx, totalDy, threshold = DEFAULT_DRAG_THRESHOLD) {
    const distance = Math.hypot(totalDx, totalDy);

    if (distance < threshold)
        return {decision: DragDecision.PENDING, distance};

    if (Math.abs(totalDx) > Math.abs(totalDy))
        return {decision: DragDecision.START_HORIZONTAL, distance};

    return {decision: DragDecision.IGNORE_VERTICAL, distance};
}

export function pointerDeltaToSwipeDelta(pointerDx, {
    sensitivity = DEFAULT_SENSITIVITY,
    invertDirection = false,
} = {}) {
    const direction = invertDirection ? 1 : -1;
    return pointerDx * sensitivity * direction;
}

export function trimSamples(samples, now, windowMs = EVENT_HISTORY_THRESHOLD_MS) {
    const thresholdTime = now - windowMs;
    return samples.filter(sample => sample.time >= thresholdTime);
}

export function appendSample(samples, time, value, windowMs = EVENT_HISTORY_THRESHOLD_MS) {
    return trimSamples([...samples, {time, value}], time, windowMs);
}

export function velocityFromSamples(samples) {
    if (samples.length < 2)
        return 0;

    const first = samples[0];
    const last = samples[samples.length - 1];
    const dt = last.time - first.time;

    if (dt <= 0)
        return 0;

    return (last.value - first.value) / dt;
}

export function releaseProgressForDrag({
    points,
    initialProgress,
    progress,
    velocity = 0,
    velocityThreshold = 0.4,
}) {
    const currentPoint = initialProgress;
    const nextPoint = points.find(point => point > currentPoint);
    const previousPoint = points.findLast(point => point < currentPoint);

    if (Math.abs(velocity) > velocityThreshold) {
        if (velocity > 0)
            return nextPoint ?? currentPoint;
        return previousPoint ?? currentPoint;
    }

    if (points.length === 0)
        return currentPoint;

    return points.reduce((closest, point) => {
        if (Math.abs(point - progress) < Math.abs(closest - progress))
            return point;

        return closest;
    }, points[0]);
}

export function finiteOr(value, fallback) {
    return Number.isFinite(value) ? value : fallback;
}
