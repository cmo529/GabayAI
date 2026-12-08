import { computed, defineComponent, h, ref } from 'vue';
import type { DefineComponent, SVGAttributes, VNode } from 'vue';

export type AnimatedSvgTag = 'path' | 'circle' | 'line' | 'rect' | 'g';

export interface AnimatedSvgNode {
    tag: AnimatedSvgTag;
    attrs: Record<string, string | number | undefined>;
    children?: AnimatedSvgNode[];
}

export interface AnimatedIconProps {
    size?: number | string;
    strokeWidth?: number | string;
    animate?: boolean;
    animateOnMount?: boolean;
}

export interface AnimatedIconHandle {
    startAnimation: () => void;
    stopAnimation: () => void;
}

export type AnimatedIconComponent = DefineComponent<AnimatedIconProps & SVGAttributes>;

function renderNodes(nodes: AnimatedSvgNode[]): VNode[] {
    return nodes.map((node) => h(node.tag, node.attrs, node.children ? renderNodes(node.children) : undefined));
}

export function createAnimatedIcon(
    displayName: string,
    animationClass: string,
    nodes: AnimatedSvgNode[],
): AnimatedIconComponent {
    return defineComponent({
        name: displayName,
        props: {
            size: {
                type: [Number, String],
                default: 24,
            },
            strokeWidth: {
                type: [Number, String],
                default: 2,
            },
            animate: {
                type: Boolean,
                default: false,
            },
            animateOnMount: {
                type: Boolean,
                default: false,
            },
        },
        setup(props, { expose }) {
            const manualAnimate = ref(false);
            const isActive = computed(() => Boolean(props.animate || manualAnimate.value));

            expose({
                startAnimation: () => {
                    manualAnimate.value = true;
                },
                stopAnimation: () => {
                    manualAnimate.value = false;
                },
            } satisfies AnimatedIconHandle);

            return () =>
                h(
                    'svg',
                    {
                        xmlns: 'http://www.w3.org/2000/svg',
                        width: props.size,
                        height: props.size,
                        viewBox: '0 0 24 24',
                        fill: 'none',
                        stroke: 'currentColor',
                        'stroke-width': props.strokeWidth,
                        'stroke-linecap': 'round',
                        'stroke-linejoin': 'round',
                        'aria-hidden': 'true',
                        class: ['lucide-animated', animationClass],
                        'data-animate': isActive.value ? 'true' : undefined,
                        'data-animate-mount': props.animateOnMount ? 'true' : undefined,
                    },
                    renderNodes(nodes),
                );
        },
    }) as AnimatedIconComponent;
}
