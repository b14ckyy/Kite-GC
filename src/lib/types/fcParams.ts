// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Mirror of the backend FC parameter model (src-tauri/src/fc_params/mod.rs). Types only.

export type ParamKind = 'u8' | 'i8' | 'u16' | 'i16' | 'u32' | 'i32' | 'float' | 'text';

/** Integers never travel as floats; `fc_params_write` takes the same shape. */
export type ParamValue =
	| { type: 'int'; value: number }
	| { type: 'float'; value: number }
	| { type: 'text'; value: string };

export interface ParamEntry {
	name: string;
	kind: ParamKind;
	value: ParamValue;
	/** Text: `max` is the maximum length, `min` is null. */
	min: number | null;
	max: number | null;
	default: ParamValue | null;
	/** INAV lookup table: option i has the value `min + i`. */
	options: string[] | null;
	block: string;
	/** The FC's own index (INAV: SETTING_INFO's absolute index; MAVLink: param_index); null when unknown. */
	index: number | null;
}

export interface ParamBlock {
	id: string;
	label: string;
	count: number;
}

/** `fc-params-progress`, stamped with the vehicle like every per-vehicle event. */
export interface ParamProgressEvent {
	done: number;
	total: number;
	vehicleId: string;
	linkId: number;
}

/** Error codes of the fc_params_* commands; `rejected:<value>` and `incomplete:<n>` carry a suffix. */
export type ParamErrorCode =
	| 'timeout'
	| 'rejected'
	| 'refused_armed'
	| 'not_connected'
	| 'cancelled'
	| 'unsupported'
	| 'invalid_value'
	| `rejected:${string}`
	| `incomplete:${number}`;

/** Descriptions and limits from outside the FC link (`fc_params_meta`), keyed by parameter name. */
export interface ParamMeta {
	name: string;
	displayName: string | null;
	description: string | null;
	units: string | null;
	min: number | null;
	max: number | null;
	default: ParamValue | null;
	increment: number | null;
	decimals: number | null;
	/** Enum: the value and its label. */
	values: { value: number; label: string }[] | null;
	/** Bitmask: the bit index and its label. */
	bitmask: { bit: number; label: string }[] | null;
	rebootRequired: boolean;
	readOnly: boolean;
	group: string | null;
}

export interface ParamMetaSet {
	system: 'inav' | 'ardupilot' | 'px4';
	/** The firmware version the set was asked for, e.g. `9.1.0` or `Plane-4.6`. */
	version: string;
	/** False when no set for this exact version exists and a neighbouring one was taken. */
	exact: boolean;
	/** Unix seconds of the fetch. */
	fetchedAt: number;
	/** In the source's order (INAV: the order of the settings file). */
	entries: ParamMeta[];
}

/** Error codes of `fc_params_meta`. */
export type ParamMetaErrorCode = 'offline' | 'not_found' | 'not_connected' | 'unsupported' | 'parse' | 'cancelled';
