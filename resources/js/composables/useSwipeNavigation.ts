import { computed, onBeforeUnmount, ref, toValue, watch, type ComputedRef, type MaybeRefOrGetter, type Ref } from 'vue';

export interface UseSwipeNavigationOptions {
    canPrev: MaybeRefOrGetter<boolean>;
    canNext: MaybeRefOrGetter<boolean>;
    disabled?: MaybeRefOrGetter<boolean>;
    onPrev: () => void;
    onNext: () => void;
    threshold?: number;
    velocityThreshold?: number;
    flickMinDistance?: number;
    allowMouse?: boolean;
    allowWheel?: boolean;
    rotationFactor?: number;
}

export interface UseSwipeNavigationReturn {
    targetRef: Ref<HTMLElement | null>;
    dragOffsetX: Ref<number>;
    isDragging: Ref<boolean>;
    isSnappingBack: Ref<boolean>;
    swipeProgress: ComputedRef<number>;
    swipeIntent: ComputedRef<'prev' | 'next' | null>;
    isBlockedIntent: ComputedRef<boolean>;
    willCommit: ComputedRef<boolean>;
    dragStyle: ComputedRef<Record<string, string>>;
    resetDrag: () => void;
    wasRecentSwipe: () => boolean;
}

type GestureLock = 'idle' | 'pending' | 'horizontal' | 'vertical';

const IGNORE_SELECTOR = 'input, textarea, select, [contenteditable="true"], [data-no-swipe]';
const SNAP_BACK_DURATION_MS = 240;
const COMMIT_FALLBACK_RESET_MS = 260;
const RECENT_SWIPE_WINDOW_MS = 220;
const CLICK_SUPPRESS_WINDOW_MS = 120;
const WHEEL_THRESHOLD_PX = 55;
const WHEEL_IDLE_RESET_MS = 140;
const WHEEL_COOLDOWN_MS = 420;

function shouldIgnoreTarget(target: EventTarget | null): boolean {
    if (!(target instanceof Element)) {
        return false;
    }
    return Boolean(target.closest(IGNORE_SELECTOR));
}

function hasHorizontalScrollAncestor(target: EventTarget | null, boundary: HTMLElement): boolean {
    if (typeof window === 'undefined' || !(target instanceof HTMLElement)) {
        return false;
    }

    let node: HTMLElement | null = target;
    while (node && node !== boundary) {
        if (node.scrollWidth > node.clientWidth + 2) {
            const overflowX = window.getComputedStyle(node).overflowX;
            if (overflowX === 'auto' || overflowX === 'scroll') {
                return true;
            }
        }
        node = node.parentElement;
    }

    return false;
}

function applyDragResistance(rawDx: number, allowed: boolean): number {
    if (rawDx === 0) {
        return 0;
    }

    const sign = Math.sign(rawDx);
    const abs = Math.abs(rawDx);

    if (!allowed) {
        return sign * Math.min(36, abs * 0.22);
    }

    if (abs <= 160) {
        return rawDx;
    }

    return sign * Math.min(240, 160 + (abs - 160) * 0.35);
}

export function useSwipeNavigation(options: UseSwipeNavigationOptions): UseSwipeNavigationReturn {
    const velocityThreshold = options.velocityThreshold ?? 0.45;
    const flickMinDistance = options.flickMinDistance ?? 28;
    const allowMouse = options.allowMouse ?? true;
    const allowWheel = options.allowWheel ?? true;
    const rotationFactor = options.rotationFactor ?? 0;

    const targetRef = ref<HTMLElement | null>(null);
    const dragOffsetX = ref(0);
    const isDragging = ref(false);
    const isSnappingBack = ref(false);

    const rawDx = ref(0);
    const currentVelocityX = ref(0);
    const effectiveThreshold = ref(options.threshold ?? 72);

    let isCommitting = false;
    let activePointerId: number | null = null;
    let activePointerType = '';
    let lockState: GestureLock = 'idle';
    let startX = 0;
    let startY = 0;
    let lastMoveX = 0;
    let lastMoveTime = 0;
    let lastSwipeEndTime = -Infinity;

    let snapBackTimer: ReturnType<typeof setTimeout> | null = null;
    let commitResetTimer: ReturnType<typeof setTimeout> | null = null;
    let wheelResetTimer: ReturnType<typeof setTimeout> | null = null;
    let clickSuppressTimer: ReturnType<typeof setTimeout> | null = null;
    let clickSuppressListener: ((event: MouseEvent) => void) | null = null;

    let wheelAccumX = 0;
    let wheelCooldownUntil = 0;

    function clearTimer(timer: ReturnType<typeof setTimeout> | null): null {
        if (timer !== null) {
            clearTimeout(timer);
        }
        return null;
    }

    function clearClickSuppressor(): void {
        clickSuppressTimer = clearTimer(clickSuppressTimer);
        if (clickSuppressListener && typeof window !== 'undefined') {
            window.removeEventListener('click', clickSuppressListener, true);
        }
        clickSuppressListener = null;
    }

    function suppressTrailingClick(): void {
        if (typeof window === 'undefined') {
            return;
        }
        clearClickSuppressor();

        const handler = (event: MouseEvent) => {
            event.preventDefault();
            event.stopPropagation();
            clearClickSuppressor();
        };

        clickSuppressListener = handler;
        window.addEventListener('click', handler, true);
        clickSuppressTimer = setTimeout(() => {
            clearClickSuppressor();
        }, CLICK_SUPPRESS_WINDOW_MS);
    }

    function computeThreshold(el: HTMLElement | null): number {
        if (options.threshold !== undefined) {
            return options.threshold;
        }
        const width = el?.clientWidth ?? 0;
        if (width > 0) {
            return Math.min(110, Math.max(56, width * 0.2));
        }
        return 72;
    }

    function clearPointerTracking(): void {
        activePointerId = null;
        activePointerType = '';
        lockState = 'idle';
        rawDx.value = 0;
        currentVelocityX.value = 0;
    }

    function resetDrag(): void {
        snapBackTimer = clearTimer(snapBackTimer);
        commitResetTimer = clearTimer(commitResetTimer);
        clearPointerTracking();
        isCommitting = false;
        isDragging.value = false;
        isSnappingBack.value = false;
        dragOffsetX.value = 0;
    }

    function triggerSnapBack(): void {
        snapBackTimer = clearTimer(snapBackTimer);
        commitResetTimer = clearTimer(commitResetTimer);
        clearPointerTracking();
        isCommitting = false;
        isDragging.value = false;

        if (dragOffsetX.value === 0) {
            isSnappingBack.value = false;
            return;
        }

        isSnappingBack.value = true;
        dragOffsetX.value = 0;
        snapBackTimer = setTimeout(() => {
            isSnappingBack.value = false;
            snapBackTimer = null;
        }, SNAP_BACK_DURATION_MS);
    }

    function releasePointerCaptureSafely(el: HTMLElement, pointerId: number): void {
        try {
            if (el.hasPointerCapture(pointerId)) {
                el.releasePointerCapture(pointerId);
            }
        } catch {
            // Ignore when pointer capture was already released by the browser.
        }
    }

    function wasRecentSwipe(): boolean {
        return typeof performance !== 'undefined' && performance.now() - lastSwipeEndTime < RECENT_SWIPE_WINDOW_MS;
    }

    const swipeIntent = computed<'prev' | 'next' | null>(() => {
        if (dragOffsetX.value > 2) return 'prev';
        if (dragOffsetX.value < -2) return 'next';
        return null;
    });

    const isBlockedIntent = computed(() => {
        if (swipeIntent.value === 'prev') return !toValue(options.canPrev);
        if (swipeIntent.value === 'next') return !toValue(options.canNext);
        return false;
    });

    const swipeProgress = computed(() => {
        const threshold = effectiveThreshold.value || 72;
        if (dragOffsetX.value === 0) return 0;
        return Math.max(-1, Math.min(1, dragOffsetX.value / threshold));
    });

    const willCommit = computed(() => {
        if (!isDragging.value || isBlockedIntent.value || swipeIntent.value === null) {
            return false;
        }
        const absDx = Math.abs(rawDx.value);
        const absVx = Math.abs(currentVelocityX.value);
        return absDx >= effectiveThreshold.value || (absVx >= velocityThreshold && absDx >= flickMinDistance);
    });

    const dragStyle = computed<Record<string, string>>((): Record<string, string> => {
        if (dragOffsetX.value === 0 && !isSnappingBack.value) {
            return {};
        }

        if (isSnappingBack.value) {
            return {
                transform: 'translateX(0px)',
                transition: `transform ${SNAP_BACK_DURATION_MS}ms cubic-bezier(0.22, 1, 0.36, 1)`,
                willChange: 'transform',
            };
        }

        const rotate = rotationFactor > 0 ? ` rotate(${(dragOffsetX.value * rotationFactor).toFixed(2)}deg)` : '';

        return {
            transform: `translateX(${dragOffsetX.value.toFixed(1)}px)${rotate}`,
            transition: 'none',
            willChange: 'transform',
        };
    });

    watch(
        () => Boolean(toValue(options.disabled)),
        (isDisabled) => {
            if (isDisabled && (isDragging.value || activePointerId !== null)) {
                triggerSnapBack();
            }
        },
    );

    watch(
        targetRef,
        (el, _prev, onCleanup) => {
            if (!el) return;

            const onPointerDown = (event: PointerEvent) => {
                if (toValue(options.disabled)) return;
                if (activePointerId !== null) return;
                if (event.pointerType === 'mouse' && (!allowMouse || event.button !== 0)) return;
                if (shouldIgnoreTarget(event.target)) return;
                if (event.pointerType === 'mouse' && hasHorizontalScrollAncestor(event.target, el)) return;

                snapBackTimer = clearTimer(snapBackTimer);
                commitResetTimer = clearTimer(commitResetTimer);
                isCommitting = false;
                isSnappingBack.value = false;

                effectiveThreshold.value = computeThreshold(el);
                activePointerId = event.pointerId;
                activePointerType = event.pointerType;
                lockState = 'pending';
                startX = event.clientX;
                startY = event.clientY;
                lastMoveX = event.clientX;
                lastMoveTime = performance.now();
                rawDx.value = 0;
                currentVelocityX.value = 0;
            };

            const onPointerMove = (event: PointerEvent) => {
                if (event.pointerId !== activePointerId) return;
                if (toValue(options.disabled)) {
                    triggerSnapBack();
                    return;
                }

                const dx = event.clientX - startX;
                const dy = event.clientY - startY;

                if (lockState === 'vertical') {
                    return;
                }

                if (lockState === 'pending') {
                    const dist = Math.hypot(dx, dy);
                    if (dist < 10) {
                        return;
                    }

                    if (Math.abs(dy) >= Math.abs(dx) * 0.85) {
                        lockState = 'vertical';
                        return;
                    }

                    if (Math.abs(dx) >= 12 && Math.abs(dx) > Math.abs(dy) * 1.25) {
                        lockState = 'horizontal';
                        isDragging.value = true;

                        try {
                            el.setPointerCapture(event.pointerId);
                        } catch {
                            // Ignore browsers that disallow pointer capture on synthetic events.
                        }

                        if (activePointerType === 'mouse' && typeof window !== 'undefined') {
                            window.getSelection()?.removeAllRanges();
                        }
                    } else {
                        return;
                    }
                }

                const now = performance.now();
                const dt = now - lastMoveTime;
                if (dt > 0) {
                    const instantVx = (event.clientX - lastMoveX) / dt;
                    currentVelocityX.value = currentVelocityX.value * 0.45 + instantVx * 0.55;
                }
                lastMoveX = event.clientX;
                lastMoveTime = now;

                rawDx.value = dx;
                const intentAllowed = dx > 0 ? Boolean(toValue(options.canPrev)) : Boolean(toValue(options.canNext));
                dragOffsetX.value = applyDragResistance(dx, intentAllowed);
            };

            const onPointerUp = (event: PointerEvent) => {
                if (event.pointerId !== activePointerId) return;
                releasePointerCaptureSafely(el, event.pointerId);

                if (lockState !== 'horizontal') {
                    clearPointerTracking();
                    return;
                }

                lastSwipeEndTime = performance.now();
                suppressTrailingClick();

                const finalDx = rawDx.value;
                const finalVx = currentVelocityX.value;
                const intent = finalDx > 0 ? 'prev' : finalDx < 0 ? 'next' : null;
                const intentAllowed =
                    intent === 'prev'
                        ? Boolean(toValue(options.canPrev))
                        : intent === 'next'
                          ? Boolean(toValue(options.canNext))
                          : false;

                const threshold = effectiveThreshold.value || 72;
                const absDx = Math.abs(finalDx);
                const absVx = Math.abs(finalVx);
                const sameDirectionFlick =
                    absVx >= velocityThreshold &&
                    absDx >= flickMinDistance &&
                    Math.sign(finalVx) === Math.sign(finalDx);
                const shouldCommit =
                    !toValue(options.disabled) && intentAllowed && (absDx >= threshold || sameDirectionFlick);

                if (shouldCommit && intent !== null) {
                    isDragging.value = false;
                    isSnappingBack.value = false;
                    isCommitting = true;
                    clearPointerTracking();

                    commitResetTimer = setTimeout(() => {
                        if (isCommitting) {
                            resetDrag();
                        }
                    }, COMMIT_FALLBACK_RESET_MS);

                    if (intent === 'prev') {
                        options.onPrev();
                    } else {
                        options.onNext();
                    }
                    return;
                }

                triggerSnapBack();
            };

            const onPointerCancel = (event: PointerEvent) => {
                if (event.pointerId !== activePointerId) return;
                releasePointerCaptureSafely(el, event.pointerId);
                triggerSnapBack();
            };

            const onWheel = (event: WheelEvent) => {
                if (!allowWheel || toValue(options.disabled) || isDragging.value) return;
                if (event.ctrlKey) return;
                if (hasHorizontalScrollAncestor(event.target, el)) return;

                if (Math.abs(event.deltaX) <= Math.abs(event.deltaY) * 1.5 || Math.abs(event.deltaX) < 4) {
                    return;
                }

                const now = performance.now();
                if (now < wheelCooldownUntil) {
                    return;
                }

                wheelAccumX += event.deltaX;
                wheelResetTimer = clearTimer(wheelResetTimer);
                wheelResetTimer = setTimeout(() => {
                    wheelAccumX = 0;
                    wheelResetTimer = null;
                }, WHEEL_IDLE_RESET_MS);

                if (wheelAccumX >= WHEEL_THRESHOLD_PX) {
                    wheelAccumX = 0;
                    wheelResetTimer = clearTimer(wheelResetTimer);
                    if (toValue(options.canNext)) {
                        wheelCooldownUntil = now + WHEEL_COOLDOWN_MS;
                        options.onNext();
                    }
                } else if (wheelAccumX <= -WHEEL_THRESHOLD_PX) {
                    wheelAccumX = 0;
                    wheelResetTimer = clearTimer(wheelResetTimer);
                    if (toValue(options.canPrev)) {
                        wheelCooldownUntil = now + WHEEL_COOLDOWN_MS;
                        options.onPrev();
                    }
                }
            };

            el.addEventListener('pointerdown', onPointerDown);
            el.addEventListener('pointermove', onPointerMove);
            el.addEventListener('pointerup', onPointerUp);
            el.addEventListener('pointercancel', onPointerCancel);
            if (allowWheel) {
                el.addEventListener('wheel', onWheel, { passive: true });
            }

            onCleanup(() => {
                el.removeEventListener('pointerdown', onPointerDown);
                el.removeEventListener('pointermove', onPointerMove);
                el.removeEventListener('pointerup', onPointerUp);
                el.removeEventListener('pointercancel', onPointerCancel);
                if (allowWheel) {
                    el.removeEventListener('wheel', onWheel);
                }
                resetDrag();
            });
        },
        { immediate: true },
    );

    onBeforeUnmount(() => {
        clearClickSuppressor();
        wheelResetTimer = clearTimer(wheelResetTimer);
        resetDrag();
    });

    return {
        targetRef,
        dragOffsetX,
        isDragging,
        isSnappingBack,
        swipeProgress,
        swipeIntent,
        isBlockedIntent,
        willCommit,
        dragStyle,
        resetDrag,
        wasRecentSwipe,
    };
}
