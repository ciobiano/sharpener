import {
	LINUX_ARM64_URL,
	LINUX_X86_64_URL,
	VERSION,
	WINDOWS_ARM64_URL,
	WINDOWS_X64_URL
} from './site.js';

export type Os = 'mac' | 'windows' | 'linux';

/** What the visitor is on. `mobile` means a phone or tablet, which Sharpener doesn't run on. */
export interface Visitor {
	os: Os | 'mobile' | null;
	arm: boolean;
}

/** One file to download. `href` for the Mac is the `/download` redirect, which always serves the DMG. */
export interface Package {
	href: string;
	file: string;
	/** What the button or link says, such as "Download for Windows". */
	label: string;
	/** Which build it is, such as "Standard (x64)". */
	kind: string;
	/** "Mac", "Windows" or "Linux". */
	system: string;
}

export const MAC: Package = {
	href: '/download',
	file: 'Sharpener.dmg',
	label: 'Download for Mac',
	kind: 'Apple Silicon and Intel',
	system: 'Mac'
};

export const WINDOWS: Record<'x64' | 'arm', Package> = {
	x64: {
		href: WINDOWS_X64_URL,
		file: `Sharpener-${VERSION}-windows-x64.zip`,
		label: 'Download for Windows',
		kind: 'Standard (x64)',
		system: 'Windows'
	},
	arm: {
		href: WINDOWS_ARM64_URL,
		file: `Sharpener-${VERSION}-windows-arm64.zip`,
		label: 'Download for Windows on Arm',
		kind: 'Arm (ARM64)',
		system: 'Windows'
	}
};

export const LINUX: Record<'x64' | 'arm', Package> = {
	x64: {
		href: LINUX_X86_64_URL,
		file: `Sharpener-${VERSION}-linux-x86_64.tar.gz`,
		label: 'Download for Linux',
		kind: 'Standard (x86_64)',
		system: 'Linux'
	},
	arm: {
		href: LINUX_ARM64_URL,
		file: `Sharpener-${VERSION}-linux-arm64.tar.gz`,
		label: 'Download for Linux on Arm',
		kind: 'Arm (ARM64)',
		system: 'Linux'
	}
};

/** The download that fits the visitor, or none for a phone or a system we can't tell. */
export function packageFor(v: Visitor): Package | null {
	const arch = v.arm ? 'arm' : 'x64';
	if (v.os === 'mac') return MAC;
	if (v.os === 'windows') return WINDOWS[arch];
	if (v.os === 'linux') return LINUX[arch];
	return null;
}

interface UserAgentData {
	platform?: string;
	mobile?: boolean;
	getHighEntropyValues?(hints: string[]): Promise<{ architecture?: string }>;
}

/**
 * Works out the visitor's system in the browser. Chrome and Edge report the processor through
 * User-Agent Client Hints; other browsers rarely do, so Arm falls back to the standard build,
 * which Windows on Arm also runs.
 */
export async function detect(): Promise<Visitor> {
	const nav = navigator as Navigator & { userAgentData?: UserAgentData };
	const ua = nav.userAgent;
	const data = nav.userAgentData;
	const platform = data?.platform || nav.platform || '';
	// iPads ask for the desktop site and say they're Macs, but they have a touch screen.
	const ipad = /Mac/i.test(platform) && nav.maxTouchPoints > 1;
	if (data?.mobile || ipad || /Android|iPhone|iPad|iPod/i.test(ua)) return { os: 'mobile', arm: false };
	let os: Os | null = null;
	if (/CrOS/i.test(ua)) os = null;
	else if (/Win/i.test(platform) || /Windows/i.test(ua)) os = 'windows';
	else if (/Mac/i.test(platform) || /Mac OS X/i.test(ua)) os = 'mac';
	else if (/Linux|X11/i.test(`${platform} ${ua}`)) os = 'linux';
	let arm = /aarch64|arm64/i.test(`${nav.platform ?? ''} ${ua}`);
	if (os !== 'mac' && data?.getHighEntropyValues) {
		try {
			const { architecture } = await data.getHighEntropyValues(['architecture']);
			if (architecture) arm = architecture === 'arm';
		} catch {
			// The browser declined; keep the guess from the user agent.
		}
	}
	return { os, arm };
}
