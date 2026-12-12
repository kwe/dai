import { Link, router, usePage, usePoll } from '@inertiajs/react';
import { useEffect, useState } from 'react';

import type { Design, DesignId, SharedProps } from '@/types/fleet';

interface Props {
    designs: Design[];
    current: DesignId;
}

export function designUrl(id: DesignId): string {
    return `/designs/${id}`;
}

export default function DesignSwitcher({ designs, current }: Props) {
    const [open, setOpen] = useState(false);
    const { live, user, status } = usePage<SharedProps>().props;
    const [notice, setNotice] = useState(status);
    const currentName = designs.find((design) => design.id === current)?.name ?? current;

    useEffect(() => setNotice(status), [status]);

    // The sync runs every minute, so a live dashboard reloads its props to keep up...
    usePoll(30_000, {}, { autoStart: live });

    return (
        <>
            {notice && (
                <div
                    role="status"
                    className="fixed bottom-20 left-4 z-50 flex max-w-[min(32rem,calc(100vw-2rem))] items-start gap-3 rounded-xl border border-[#F87171]/40 bg-[#2A1416]/95 px-4 py-3 font-[Inter,system-ui,sans-serif] text-[13px] text-[#FECACA] shadow-[0_12px_32px_rgba(0,0,0,0.35)]"
                >
                    <span className="flex-1">{notice}</span>
                    <button
                        type="button"
                        onClick={() => setNotice(null)}
                        aria-label="Dismiss"
                        className="cursor-pointer border-0 bg-transparent p-0 text-[#FECACA] hover:text-white"
                    >
                        ✕
                    </button>
                </div>
            )}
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
                                    design.id === current
                                        ? 'bg-white text-[#15171C]'
                                        : 'text-[#D5D8DE] hover:bg-white/10'
                                }`}
                            >
                                {design.name}
                            </Link>
                        ))}
                    </div>
                )}
                {!live && (
                    <span
                        title="Set up a GitHub App to see your own repositories"
                        className="flex min-h-10 items-center rounded-full px-3 text-[12px] font-medium text-[#FBBF24]"
                    >
                        Demo data
                    </span>
                )}
                {user && (
                    <span className="flex min-h-10 items-center gap-2 pr-1 pl-2">
                        {user.avatarUrl && <img src={user.avatarUrl} alt="" className="size-6 rounded-full" />}
                        <span className="text-[#D5D8DE]">{user.name}</span>
                        <button
                            type="button"
                            onClick={() => router.post('/logout')}
                            className="flex min-h-10 cursor-pointer items-center rounded-full border-0 bg-transparent px-3 text-[13px] text-[#A4AAB5] hover:bg-white/10 hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white"
                        >
                            Sign out
                        </button>
                    </span>
                )}
            </nav>
        </>
    );
}
