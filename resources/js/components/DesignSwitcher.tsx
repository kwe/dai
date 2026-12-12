import { Link } from '@inertiajs/react';
import { useState } from 'react';

import type { Design, DesignId } from '@/types/fleet';

interface Props {
    designs: Design[];
    current: DesignId;
}

export function designUrl(id: DesignId): string {
    return `/designs/${id}`;
}

export default function DesignSwitcher({ designs, current }: Props) {
    const [open, setOpen] = useState(false);
    const currentName = designs.find((design) => design.id === current)?.name ?? current;

    return (
        <nav
            aria-label="Dashboard designs"
            className="fixed bottom-4 left-4 z-50 flex max-w-[calc(100vw-2rem)] flex-wrap items-center gap-1 rounded-full border border-white/15 bg-[#15171C]/95 p-1 font-[Inter,system-ui,sans-serif] text-[13px] text-white shadow-[0_12px_32px_rgba(0,0,0,0.35)] backdrop-blur"
        >
            <button
                type="button"
                aria-expanded={open}
                aria-controls="design-switcher-options"
                onClick={() => setOpen(!open)}
                className="flex min-h-10 cursor-pointer items-center gap-2 rounded-full border-0 bg-transparent px-3 text-[13px] text-white hover:bg-white/10 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white"
            >
                <span className="text-[11px] font-semibold tracking-[0.06em] text-[#A4AAB5] uppercase">Design</span>
                {!open && <span className="font-medium">{currentName}</span>}
                <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
                    <path
                        d={open ? 'M6.5 2L3.5 5l3 3' : 'M3.5 2l3 3-3 3'}
                        stroke="currentColor"
                        strokeWidth="1.5"
                        strokeLinecap="round"
                    />
                </svg>
            </button>
            {open && (
                <div id="design-switcher-options" className="flex flex-wrap items-center gap-1">
                    {designs.map((design) => (
                        <Link
                            key={design.id}
                            href={designUrl(design.id)}
                            title={design.description}
                            aria-current={design.id === current ? 'page' : undefined}
                            preserveScroll
                            className={`flex min-h-10 items-center rounded-full px-4 font-medium no-underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white ${
                                design.id === current ? 'bg-white text-[#15171C]' : 'text-[#D5D8DE] hover:bg-white/10'
                            }`}
                        >
                            {design.name}
                        </Link>
                    ))}
                </div>
            )}
        </nav>
    );
}
