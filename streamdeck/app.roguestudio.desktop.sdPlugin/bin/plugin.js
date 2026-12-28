import { createRequire } from "node:module";
import path, { join } from "node:path";
import { cwd } from "node:process";
import fs, { existsSync, readFileSync } from "node:fs";
import { randomUUID } from "node:crypto";
// \0rolldown/runtime.js
var __create = Object.create;
var __defProp = Object.defineProperty;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __getProtoOf = Object.getPrototypeOf;
var __hasOwnProp = Object.prototype.hasOwnProperty;
var __esmMin = (fn, res, err) => () => {
	if (err) throw err[0];
	try {
		return fn && (res = fn(fn = 0)), res;
	} catch (e) {
		throw err = [e], e;
	}
};
var __commonJSMin = (cb, mod) => () => (mod || (cb((mod = { exports: {} }).exports, mod, mod.exports), cb = null), mod.exports);
var __exportAll = (all, flags) => {
	let target = Object.setPrototypeOf({}, null);
	for (var name in all) __defProp(target, name, {
		get: all[name],
		enumerable: true
	});
	if (!(flags & 1)) __defProp(target, Symbol.toStringTag, { value: "Module" });
	return flags & 2 ? target : Object.preventExtensions(target);
};
var __copyProps = (to, from, except, desc) => {
	if (from && typeof from === "object" || typeof from === "function") {
		for (let key of __getOwnPropNames(from)) if (!__hasOwnProp.call(to, key) && key !== except) {
			desc = __getOwnPropDesc(from, key);
			__defProp(to, key, {
				get: desc && desc.get && !desc.configurable ? desc.get : () => from[key],
				enumerable: !desc || desc.enumerable
			});
		}
	}
	return to;
};
var __toESM = (mod, isNodeMode, target) => (target = mod != null ? __create(__getProtoOf(mod)) : {}, __copyProps(isNodeMode || !mod || !mod.__esModule || !__hasOwnProp.call(mod, "default") ? __defProp(target, "default", {
	value: mod,
	enumerable: true
}) : target, mod));
var __toCommonJS = (mod) => __hasOwnProp.call(mod, "module.exports") ? mod["module.exports"] : __copyProps(__defProp({}, "__esModule", { value: true }), mod);
var __requireESM = /* @__PURE__ */ (() => {
	var cache = /* @__PURE__ */ new WeakMap();
	return (mod) => {
		var value = cache.get(mod);
		if (value) return value;
		value = __toCommonJS(mod);
		cache.set(mod, value);
		return value;
	};
})();
var __require = /* #__PURE__ */ (() => createRequire(import.meta.url))();
// node_modules/@elgato/utils/dist/explicit-resource-management/deferred.js
/**
* Creates a {@link IDisposable} that defers the disposing to the {@link dispose} function; disposing is guarded so that it may only occur once.
* @param dispose Function responsible for disposing.
* @returns Disposable whereby the disposing is delegated to the {@link dispose}  function.
*/
function deferredDisposable(dispose) {
	let isDisposed = false;
	const guardedDispose = () => {
		if (!isDisposed) {
			dispose();
			isDisposed = true;
		}
	};
	return {
		[Symbol.dispose]: guardedDispose,
		dispose: guardedDispose
	};
}
// node_modules/@elgato/utils/dist/event-emitter.js
var DEFAULT_OPTIONS = Object.freeze({});
/**
* An event emitter that enables the listening for, and emitting of, events.
*/
var EventEmitter = class {
	/**
	* Underlying collection of events and their listeners.
	*/
	events = /* @__PURE__ */ new Map();
	/**
	* Adds the event {@link listener} for the event named {@link eventName}.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @param options Event listener options.
	* @returns This instance with the {@link listener} added.
	*/
	addListener(eventName, listener, options = DEFAULT_OPTIONS) {
		this.#add(eventName, listener, options, false);
		return this;
	}
	/**
	* Adds the event {@link listener} for the event named {@link eventName}, and returns a disposable capable of removing the event listener.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @param options Event listener options.
	* @returns A disposable that removes the listener when disposed.
	*/
	disposableOn(eventName, listener, options = DEFAULT_OPTIONS) {
		const newListener = this.#add(eventName, listener, options, false);
		return deferredDisposable(() => {
			if (newListener) this.#remove(eventName, newListener);
		});
	}
	/**
	* Emits the {@link eventName}, invoking all event listeners with the specified {@link args}.
	*
	* Only events defined by the event map can be emitted; `newListener` and `removeListener` are emitted internally.
	* @param eventName Name of the event.
	* @param args Arguments supplied to each event listener.
	* @returns `true` when there was a listener associated with the event; otherwise `false`.
	*/
	emit(eventName, ...args) {
		if (eventName === "newListener" || eventName === "removeListener") throw new Error(`Meta events "newListener" and "removeListener" cannot be emitted externally.`);
		return this.#emit(eventName, args);
	}
	/**
	* Gets the event names with event listeners.
	* @returns Event names.
	*/
	eventNames() {
		return Array.from(this.events.keys());
	}
	/**
	* Gets the number of event listeners for the event named {@link eventName}. When a {@link listener} is defined, only matching event listeners are counted.
	* @param eventName Name of the event.
	* @param listener Optional event listener to count.
	* @returns Number of event listeners.
	*/
	listenerCount(eventName, listener) {
		return (this.events.get(eventName)?.listeners ?? []).filter(({ disposed, invoke }) => !disposed && (listener === void 0 || invoke === listener)).length;
	}
	/**
	* Gets the event listeners for the event named {@link eventName}.
	* @param eventName Name of the event.
	* @returns The event listeners.
	*/
	listeners(eventName) {
		return (this.events.get(eventName)?.listeners ?? []).filter(({ disposed }) => !disposed).map(({ invoke }) => invoke);
	}
	/**
	* Removes all instances of the event {@link listener} registered with {@link eventName}.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @returns This instance with the event {@link listener} removed.
	*/
	off(eventName, listener) {
		return this.removeListener(eventName, listener);
	}
	/**
	* Adds the event {@link listener} for the event named {@link eventName}.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @param options Event listener options.
	* @returns This instance with the event {@link listener} added.
	*/
	on(eventName, listener, options = DEFAULT_OPTIONS) {
		return this.addListener(eventName, listener, options);
	}
	/**
	* Adds the **one-time** event {@link listener} for the event named {@link eventName}.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @param options Event listener options.
	* @returns This instance with the event {@link listener} added.
	*/
	once(eventName, listener, options = DEFAULT_OPTIONS) {
		this.#add(eventName, listener, {
			once: true,
			signal: options.signal
		}, false);
		return this;
	}
	/**
	* Adds the event {@link listener} to the beginning of the listeners for the event named {@link eventName}.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @param options Event listener options.
	* @returns This instance with the event {@link listener} prepended.
	*/
	prependListener(eventName, listener, options = DEFAULT_OPTIONS) {
		this.#add(eventName, listener, options, true);
		return this;
	}
	/**
	* Adds the **one-time** event {@link listener} to the beginning of the listeners for the event named {@link eventName}.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @param options Event listener options.
	* @returns This instance with the event {@link listener} prepended.
	*/
	prependOnceListener(eventName, listener, options = DEFAULT_OPTIONS) {
		this.#add(eventName, listener, {
			once: true,
			signal: options.signal
		}, true);
		return this;
	}
	/**
	* Removes all event listeners for the event named {@link eventName}.
	* @param eventName Name of the event.
	* @returns This instance with the event listeners removed
	*/
	removeAllListeners(eventName) {
		const event = this.events.get(eventName);
		if (!event) return this;
		try {
			for (const listener of [...event.listeners]) this.#dispose(eventName, listener);
		} finally {
			this.#cleanup(eventName);
		}
		return this;
	}
	/**
	* Removes all matching event {@link listener} registered with {@link eventName}.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @returns This instance with the event {@link listener} removed.
	*/
	removeListener(eventName, listener) {
		const event = this.events.get(eventName);
		if (!event) return this;
		try {
			for (const currListener of [...event.listeners]) if (currListener.invoke === listener) this.#dispose(eventName, currListener);
		} finally {
			this.#cleanup(eventName);
		}
		return this;
	}
	/**
	* Registers the event {@link listener} for the event named {@link eventName}.
	*
	* Emits `newListener` before the listener is registered (unless {@link eventName} is `newListener`). When
	* {@link EventListenerOptions.signal} is provided, the listener is removed when the signal is aborted.
	* @param eventName Name of the event.
	* @param listener Event listener function.
	* @param options Event listener options.
	* @param prepend Whether the listener is added to the beginning, rather than the end, of the event's listeners.
	* @returns The registered listener; otherwise `undefined` when {@link EventListenerOptions.signal} is, or becomes, aborted
	* before registration.
	*/
	#add(eventName, listener, options, prepend) {
		const { signal } = options;
		if (signal?.aborted) return;
		if (eventName !== "newListener") this.#emit("newListener", [eventName, listener]);
		if (signal?.aborted) return;
		const newListener = {
			disposed: false,
			invoke: listener,
			once: options.once,
			onAbort: void 0,
			signal
		};
		if (signal) {
			newListener.onAbort = () => this.#remove(eventName, newListener);
			signal.addEventListener("abort", newListener.onAbort, { once: true });
		}
		let event = this.events.get(eventName);
		if (event === void 0) {
			event = {
				listeners: [],
				needsCleanup: false
			};
			this.events.set(eventName, event);
		}
		if (prepend) event.listeners.unshift(newListener);
		else event.listeners.push(newListener);
		return newListener;
	}
	/**
	* Removes disposed listeners from the event named {@link eventName}, and deletes the event when no listeners remain.
	*
	* Disposing of a listener only flags it; this performs the removal, and is called once an operation has finished
	* disposing of listeners.
	* @param eventName Name of the event.
	*/
	#cleanup(eventName) {
		const event = this.events.get(eventName);
		if (!event?.needsCleanup) return;
		event.needsCleanup = false;
		const { listeners } = event;
		let write = 0;
		for (const listener of listeners) if (!listener.disposed) listeners[write++] = listener;
		listeners.length = write;
		if (write === 0) this.events.delete(eventName);
	}
	/**
	* Disposes of the {@link listener}, flagging it, and the event named {@link eventName}, for cleanup.
	*
	* Unregisters the abort handler from the listener's signal, and emits `removeListener` unless the listener belongs to
	* `removeListener`, or was removed by its signal being aborted.
	* @param eventName Name of the event the listener is registered with.
	* @param listener Listener to dispose of.
	*/
	#dispose(eventName, listener) {
		if (listener.disposed) return;
		listener.disposed = true;
		const event = this.events.get(eventName);
		if (event) event.needsCleanup = true;
		const { onAbort, signal } = listener;
		if (signal && onAbort) signal.removeEventListener("abort", onAbort);
		if (eventName !== "removeListener" && signal?.aborted !== true) this.#emit("removeListener", [eventName, listener.invoke]);
	}
	/**
	* Emits the {@link eventName}, invoking all event listeners with the specified {@link args}.
	* @param eventName Name of the event, including built-in events.
	* @param args Arguments supplied to each event listener.
	* @returns `true` when there was a listener associated with the event; otherwise `false`.
	*/
	#emit(eventName, args) {
		const event = this.events.get(eventName);
		if (event === void 0) return false;
		let emitted = false;
		try {
			for (const listener of [...event.listeners]) {
				if (listener.disposed) continue;
				if (listener.signal?.aborted) {
					this.#dispose(eventName, listener);
					continue;
				}
				if (listener.once) this.#dispose(eventName, listener);
				emitted = true;
				const { invoke } = listener;
				invoke(...args);
			}
		} finally {
			this.#cleanup(eventName);
		}
		return emitted;
	}
	/**
	* Disposes of the {@link listener}, and immediately removes it from the event named {@link eventName}.
	* @param eventName Name of the event the listener is registered with.
	* @param listener Listener to remove.
	*/
	#remove(eventName, listener) {
		try {
			this.#dispose(eventName, listener);
		} finally {
			this.#cleanup(eventName);
		}
	}
};
// node_modules/@elgato/utils/dist/objects/freeze.js
/**
* Prevents the modification of existing property attributes and values on the value, and all of its child properties, and prevents the addition of new properties.
* @param value Value to freeze.
*/
function freeze(value) {
	if (value !== void 0 && value !== null && typeof value === "object" && !Object.isFrozen(value)) {
		Object.freeze(value);
		Object.values(value).forEach(freeze);
	}
}
// node_modules/@elgato/utils/dist/objects/get.js
/**
* Gets the value at the specified {@link path}.
* @param source Source object that is being read from.
* @param path Path to the property to get.
* @returns Value of the property.
*/
function get(source, path) {
	return path.split(".").reduce((obj, prop) => obj && obj[prop], source);
}
// node_modules/@elgato/utils/dist/i18n/provider.js
/**
* “Internationalization (i18n) provider, responsible for managing localizations and translating resources.
*/
var I18nProvider = class {
	/**
	* Backing field for the default language.
	*/
	#language;
	/**
	* Map of localized resources, indexed by their language.
	*/
	#translations = /* @__PURE__ */ new Map();
	/**
	* Function responsible for providing localized resources for a given language.
	*/
	#readTranslations;
	/**
	* Internal events handler.
	*/
	#events = new EventEmitter();
	/**
	* Initializes a new instance of the {@link I18nProvider} class.
	* @param language The default language to be used when retrieving translations for a given key.
	* @param readTranslations Function responsible for providing localized resources for a given language.
	*/
	constructor(language, readTranslations) {
		this.#language = language;
		this.#readTranslations = readTranslations;
	}
	/**
	* The default language of the provider.
	* @returns The language.
	*/
	get language() {
		return this.#language;
	}
	/**
	* The default language of the provider.
	* @param value The language.
	*/
	set language(value) {
		if (this.#language !== value) {
			this.#language = value;
			this.#events.emit("languageChange", value);
		}
	}
	/**
	* Adds an event listener that is called when the language within the provider changes.
	* @param listener Listener function to be called.
	* @returns Resource manager that, when disposed, removes the event listener.
	*/
	onLanguageChange(listener) {
		return this.#events.disposableOn("languageChange", listener);
	}
	/**
	* Translates the specified {@link key}, as defined within the resources for the {@link language}.
	* When the key is not found, the default language is checked. Alias of {@link I18nProvider.translate}.
	* @param key Key of the translation.
	* @param language Optional language to get the translation for; otherwise the default language.
	* @returns The translation; otherwise the key.
	*/
	t(key, language = this.language) {
		return this.translate(key, language);
	}
	/**
	* Translates the specified {@link key}, as defined within the resources for the {@link language}.
	* When the key is not found, the default language is checked.
	* @param key Key of the translation.
	* @param language Optional language to get the translation for; otherwise the default language.
	* @returns The translation; otherwise the key.
	*/
	translate(key, language = this.language) {
		const languages = /* @__PURE__ */ new Set([
			language,
			language.replaceAll("_", "-").split("-").at(0),
			"en"
		]);
		for (const language of languages) {
			const resource = get(this.getTranslations(language), key);
			if (resource) return resource.toString();
		}
		return key;
	}
	/**
	* Gets the translations for the specified language.
	* @param language Language whose translations are being retrieved.
	* @returns The translations; otherwise `null`.
	*/
	getTranslations(language) {
		let translations = this.#translations.get(language);
		if (translations === void 0) {
			translations = this.#readTranslations(language);
			freeze(translations);
			this.#translations.set(language, translations);
		}
		return translations;
	}
};
// node_modules/@elgato/utils/dist/enumerable.js
/**
* Provides a read-only iterable collection of items that also acts as a partial polyfill for iterator helpers.
*/
var Enumerable = class Enumerable {
	/**
	* Backing function responsible for providing the iterator of items.
	*/
	#items;
	/**
	* Backing function for {@link Enumerable.length}.
	*/
	#length;
	/**
	* Captured iterator from the underlying iterable; used to fulfil {@link IterableIterator} methods.
	*/
	#iterator;
	/**
	* Initializes a new instance of the {@link Enumerable} class.
	* @param source Source that contains the items.
	* @returns The enumerable.
	*/
	constructor(source) {
		if (source instanceof Enumerable) {
			this.#items = source.#items;
			this.#length = source.#length;
		} else if (Array.isArray(source)) {
			this.#items = () => source.values();
			this.#length = () => source.length;
		} else if (source instanceof Map || source instanceof Set) {
			this.#items = () => source.values();
			this.#length = () => source.size;
		} else {
			this.#items = source;
			this.#length = () => {
				let i = 0;
				for (const _ of this) i++;
				return i;
			};
		}
	}
	/**
	* Gets the number of items in the enumerable.
	* @returns The number of items.
	*/
	get length() {
		return this.#length();
	}
	/**
	* Gets the iterator for the enumerable.
	* @yields The items.
	*/
	*[Symbol.iterator]() {
		for (const item of this.#items()) yield item;
	}
	/**
	* Transforms each item within this iterator to an indexed pair, with each pair represented as an array.
	* @returns An iterator of indexed pairs.
	*/
	asIndexedPairs() {
		return new Enumerable(function* () {
			let i = 0;
			for (const item of this) yield [i++, item];
		}.bind(this));
	}
	/**
	* Returns an iterator with the first items dropped, up to the specified limit.
	* @param limit The number of elements to drop from the start of the iteration.
	* @returns An iterator of items after the limit.
	*/
	drop(limit) {
		if (isNaN(limit) || limit < 0) throw new RangeError("limit must be 0, or a positive number");
		return new Enumerable(function* () {
			let i = 0;
			for (const item of this) if (i++ >= limit) yield item;
		}.bind(this));
	}
	/**
	* Determines whether all items satisfy the specified predicate.
	* @param predicate Function that determines whether each item fulfils the predicate.
	* @returns `true` when all items satisfy the predicate; otherwise `false`.
	*/
	every(predicate) {
		for (const item of this) if (!predicate(item)) return false;
		return true;
	}
	/**
	* Returns an iterator of items that meet the specified predicate..
	* @param predicate Function that determines which items to filter.
	* @returns An iterator of filtered items.
	*/
	filter(predicate) {
		return new Enumerable(function* () {
			for (const item of this) if (predicate(item)) yield item;
		}.bind(this));
	}
	/**
	* Finds the first item that satisfies the specified predicate.
	* @param predicate Predicate to match items against.
	* @returns The first item that satisfied the predicate; otherwise `undefined`.
	*/
	find(predicate) {
		for (const item of this) if (predicate(item)) return item;
	}
	/**
	* Finds the last item that satisfies the specified predicate.
	* @param predicate Predicate to match items against.
	* @returns The first item that satisfied the predicate; otherwise `undefined`.
	*/
	findLast(predicate) {
		let result = void 0;
		for (const item of this) if (predicate(item)) result = item;
		return result;
	}
	/**
	* Returns an iterator containing items transformed using the specified mapper function.
	* @param mapper Function responsible for transforming each item.
	* @returns An iterator of transformed items.
	*/
	flatMap(mapper) {
		return new Enumerable(function* () {
			for (const item of this) for (const mapped of mapper(item)) yield mapped;
		}.bind(this));
	}
	/**
	* Iterates over each item, and invokes the specified function.
	* @param fn Function to invoke against each item.
	*/
	forEach(fn) {
		for (const item of this) fn(item);
	}
	/**
	* Determines whether the search item exists in the collection exists.
	* @param search Item to search for.
	* @returns `true` when the item was found; otherwise `false`.
	*/
	includes(search) {
		return this.some((item) => item === search);
	}
	/**
	* Returns an iterator of mapped items using the mapper function.
	* @param mapper Function responsible for mapping the items.
	* @returns An iterator of mapped items.
	*/
	map(mapper) {
		return new Enumerable(function* () {
			for (const item of this) yield mapper(item);
		}.bind(this));
	}
	/**
	* Captures the underlying iterable, if it is not already captured, and gets the next item in the iterator.
	* @param args Optional values to send to the generator.
	* @returns An iterator result of the current iteration; when `done` is `false`, the current `value` is provided.
	*/
	next(...args) {
		this.#iterator ??= this.#items();
		const result = this.#iterator.next(...args);
		if (result.done) this.#iterator = void 0;
		return result;
	}
	/**
	* Applies the accumulator function to each item, and returns the result.
	* @param accumulator Function responsible for accumulating all items within the collection.
	* @param initial Initial value supplied to the accumulator.
	* @returns Result of accumulating each value.
	*/
	reduce(accumulator, initial) {
		if (this.length === 0) {
			if (initial === void 0) throw new TypeError("Reduce of empty enumerable with no initial value.");
			return initial;
		}
		let result = initial;
		for (const item of this) if (result === void 0) result = item;
		else result = accumulator(result, item);
		return result;
	}
	/**
	* Acts as if a `return` statement is inserted in the generator's body at the current suspended position.
	*
	* Please note, in the context of an {@link Enumerable}, calling {@link Enumerable.return} will clear the captured iterator,
	* if there is one. Subsequent calls to {@link Enumerable.next} will result in re-capturing the underlying iterable, and
	* yielding items from the beginning.
	* @param value Value to return.
	* @returns The value as an iterator result.
	*/
	return(value) {
		this.#iterator = void 0;
		return {
			done: true,
			value
		};
	}
	/**
	* Determines whether an item in the collection exists that satisfies the specified predicate.
	* @param predicate Function used to search for an item.
	* @returns `true` when the item was found; otherwise `false`.
	*/
	some(predicate) {
		for (const item of this) if (predicate(item)) return true;
		return false;
	}
	/**
	* Returns an iterator with the items, from 0, up to the specified limit.
	* @param limit Limit of items to take.
	* @returns An iterator of items from 0 to the limit.
	*/
	take(limit) {
		if (isNaN(limit) || limit < 0) throw new RangeError("limit must be 0, or a positive number");
		return new Enumerable(function* () {
			let i = 0;
			for (const item of this) if (i++ < limit) yield item;
		}.bind(this));
	}
	/**
	* Acts as if a `throw` statement is inserted in the generator's body at the current suspended position.
	* @param e Error to throw.
	*/
	throw(e) {
		throw e;
	}
	/**
	* Converts this iterator to an array.
	* @returns The array of items from this iterator.
	*/
	toArray() {
		return Array.from(this);
	}
	/**
	* Converts this iterator to serializable collection.
	* @returns The serializable collection of items.
	*/
	toJSON() {
		return this.toArray();
	}
	/**
	* Converts this iterator to a string.
	* @returns The string.
	*/
	toString() {
		return `${this.toArray()}`;
	}
};
// node_modules/@elgato/utils/dist/explicit-resource-management/index.js
Symbol.dispose ??= Symbol("Symbol.dispose");
// node_modules/@elgato/utils/dist/lazy.js
/**
* Provides a wrapper around a value that is lazily instantiated.
*/
var Lazy = class {
	/**
	* Private backing field for {@link Lazy.value}.
	*/
	#value = void 0;
	/**
	* Factory responsible for instantiating the value.
	*/
	#valueFactory;
	/**
	* Initializes a new instance of the {@link Lazy} class.
	* @param valueFactory The factory responsible for instantiating the value.
	*/
	constructor(valueFactory) {
		this.#valueFactory = valueFactory;
	}
	/**
	* Gets the value.
	* @returns The value.
	*/
	get value() {
		if (this.#value === void 0) this.#value = this.#valueFactory();
		return this.#value;
	}
};
// node_modules/@elgato/utils/dist/promises.js
/**
* Returns an object that contains a promise and two functions to resolve or reject it.
* @returns The promise, and the resolve and reject functions.
*/
function withResolvers() {
	let resolve;
	let reject;
	return {
		promise: new Promise((res, rej) => {
			resolve = res;
			reject = rej;
		}),
		resolve,
		reject
	};
}
// node_modules/zod/v4/core/util.js
function jsonStringifyReplacer(_, value) {
	if (typeof value === "bigint") return value.toString();
	return value;
}
var Cached = class {
	constructor(getter) {
		this._getter = getter;
		this._value = void 0;
	}
	get value() {
		const getter = this._getter;
		if (getter !== void 0) {
			this._value = getter();
			this._getter = void 0;
		}
		return this._value;
	}
};
function cached(getter) {
	return new Cached(getter);
}
function cleanRegex(source) {
	const start = source.startsWith("^") ? 1 : 0;
	const end = source.endsWith("$") ? source.length - 1 : source.length;
	return source.slice(start, end);
}
var EVALUATING = /* @__PURE__*/ Symbol("evaluating");
function defineLazy(object, key, getter) {
	let value = void 0;
	Object.defineProperty(object, key, {
		get() {
			if (value === EVALUATING) return;
			if (value === void 0) {
				value = EVALUATING;
				value = getter();
			}
			return value;
		},
		set(v) {
			Object.defineProperty(object, key, { value: v });
		},
		configurable: true
	});
}
function assignProp(target, prop, value) {
	Object.defineProperty(target, prop, {
		value,
		writable: true,
		enumerable: true,
		configurable: true
	});
}
var captureStackTrace = "captureStackTrace" in Error ? Error.captureStackTrace : (..._args) => {};
function isObject(data) {
	return typeof data === "object" && data !== null && !Array.isArray(data);
}
function escapeRegex(str) {
	return str.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}
function clone(inst, def, params) {
	const cl = new inst._zod.constr(def ?? inst._zod.def);
	if (!def || params?.parent) cl._zod.parent = inst;
	return cl;
}
function normalizeParams(_params) {
	const params = _params;
	if (!params) return {};
	if (typeof params === "string") return { error: () => params };
	if (params?.message !== void 0) {
		if (params?.error !== void 0) throw new Error("Cannot specify both `message` and `error` params");
		params.error = params.message;
	}
	delete params.message;
	if (typeof params.error === "string") return {
		...params,
		error: () => params.error
	};
	return params;
}
function optionalKeys(shape) {
	return Object.keys(shape).filter((k) => {
		return shape[k]._zod.optin !== void 0 && shape[k]._zod.optout === "optional";
	});
}
function aborted(x, startIndex = 0) {
	if (x.aborted === true) return true;
	for (let i = startIndex; i < x.issues.length; i++) if (x.issues[i]?.continue !== true) return true;
	return false;
}
function explicitlyAborted(x, startIndex = 0) {
	if (x.aborted === true) return true;
	for (let i = startIndex; i < x.issues.length; i++) if (x.issues[i]?.continue === false) return true;
	return false;
}
function prefixIssues(path, issues) {
	return issues.map((iss) => {
		var _a;
		(_a = iss).path ?? (_a.path = []);
		iss.path.unshift(path);
		return iss;
	});
}
function unwrapMessage(message) {
	return typeof message === "string" ? message : message?.message;
}
/** The leading size checks of `defChecks` that set an upper bound, each paired with it. */
function sizeCaps(defChecks) {
	const caps = [];
	for (const ch of defChecks ?? []) {
		const d = ch._zod.def;
		if (!/_(length|size)$|_equals$/.test(d.check)) break;
		const max = d.maximum ?? d.length ?? d.size;
		if (max >= 0) caps.push([max, ch]);
	}
	return caps;
}
function attachSchema(issues, start, inst) {
	var _a;
	for (let i = start; i < issues.length; i++) (_a = issues[i]).schema ?? (_a.schema = inst);
}
function finalizeIssue(iss, ctx, config) {
	var _a;
	const traits = iss.inst?._zod?.traits;
	if (traits?.has("$ZodType")) {
		if (traits.has("$ZodCheck")) (_a = iss).schema ?? (_a.schema = iss.inst);
		else iss.schema = iss.inst;
	}
	const schemaError = iss.schema !== iss.inst ? iss.schema?._zod.def?.error : void 0;
	const message = iss.message ? iss.message : unwrapMessage(iss.inst?._zod.def?.error?.(iss)) ?? unwrapMessage(schemaError?.(iss)) ?? unwrapMessage(ctx?.error?.(iss)) ?? unwrapMessage(config.customError?.(iss)) ?? unwrapMessage(config.localeError?.(iss)) ?? "Invalid input";
	const full = {};
	for (const k of Object.keys(iss)) {
		if (k === "inst" || k === "schema" || k === "continue" || k === "input" || k === "__proto__") continue;
		full[k] = iss[k];
	}
	full.path ?? (full.path = []);
	full.message = message;
	if (ctx?.reportInput) full.input = iss.input;
	return full;
}
/**
* Installs a trait's members on its prototype. Each value builds that member for the instance on first read; the built value shadows the accessor as an own property, so a detached `const { parse } = schema` keeps working.
*
* Call this from a `proto` initializer, which runs once per prototype — never per instance.
*/
function members(proto, table) {
	for (const key in table) {
		const desc = Object.getOwnPropertyDescriptor(table, key);
		if (desc.get) Object.defineProperty(proto, key, {
			...desc,
			enumerable: false
		});
		else defineBound(proto, key, desc.value);
	}
}
/** Shadows a prototype member with an own value, so a getter that builds from the instance runs once. */
function own(inst, key, value, enumerable = true) {
	Object.defineProperty(inst, key, {
		configurable: true,
		writable: true,
		enumerable,
		value
	});
	return value;
}
/** Like {@link own}, for a member that was never an own data property and has to stay out of `Object.keys`. */
function hide(inst, key, value) {
	return own(inst, key, value, false);
}
function defineBound(proto, key, fn) {
	Object.defineProperty(proto, key, {
		configurable: true,
		get() {
			return this == null ? fn : own(this, key, fn.bind(this));
		},
		set(value) {
			own(this, key, value);
		}
	});
}
/** Returns the prototype to install on, or `undefined` if this group is already installed on it. */
function claim(inst, sentinel) {
	const proto = Object.getPrototypeOf(inst);
	return sentinel in proto ? void 0 : proto;
}
var installing;
var broke = false;
var breaker = {
	configurable: true,
	get() {
		broke = true;
	}
};
/**
* Installs a lazily-derived internal on the `_zod` prototype of `inst`'s
* constructor, computed from the internals object itself and cached there on
* first read. One accessor per constructor rather than one per instance.
*/
function defineLazyInternal(inst, key, compute) {
	const proto = Object.getPrototypeOf(inst._zod);
	if (key in proto && installing !== inst._zod) {
		installing = void 0;
		return;
	}
	installing = inst._zod;
	Object.defineProperty(proto, key, {
		configurable: true,
		get() {
			Object.defineProperty(this, key, breaker);
			const outer = broke;
			broke = false;
			try {
				const value = compute(this);
				if (broke) delete this[key];
				else Object.defineProperty(this, key, {
					configurable: true,
					writable: true,
					value
				});
				broke = broke || outer;
				return value;
			} catch (err) {
				delete this[key];
				broke = broke || outer;
				throw err;
			}
		},
		set(value) {
			Object.defineProperty(this, key, {
				configurable: true,
				writable: true,
				value
			});
		}
	});
}
/**
* Installs `key` on `inst`'s prototype, computed by `make` on first read and cached there as an own
* data property. One accessor per constructor rather than one per instance, because an own accessor
* puts every instance after the first into v8 dictionary mode. The key doubles as the sentinel.
*/
function installLazyProp(inst, key, make, enumerable) {
	const proto = claim(inst, key);
	if (!proto) return;
	Object.defineProperty(proto, key, {
		configurable: true,
		get() {
			const desc = {
				configurable: true,
				writable: true,
				enumerable,
				value: void 0
			};
			Object.defineProperty(this, key, desc);
			desc.value = make(this);
			Object.defineProperty(this, key, desc);
			return desc.value;
		},
		set(value) {
			Object.defineProperty(this, key, {
				configurable: true,
				writable: true,
				enumerable,
				value
			});
		}
	});
}
// node_modules/zod/v4/core/core.js
var _a;
var _zodDesc = {
	value: void 0,
	enumerable: false
};
var _E = "captureStackTrace" in Error ? Error : null;
function newError(Definition) {
	const E = _E;
	if (E) {
		const saved = E.stackTraceLimit;
		if (typeof saved === "number") {
			try {
				E.stackTraceLimit = 0;
			} catch {
				_E = null;
				return new Definition();
			}
			try {
				return new Definition();
			} finally {
				E.stackTraceLimit = saved;
			}
		}
	}
	return new Definition();
}
/* @__NO_SIDE_EFFECTS__ */
function $constructor(name, initializer, proto, params) {
	function Internals(def) {
		this.def = def;
		this.constr = _;
		this.traits = /* @__PURE__ */ new Set();
	}
	Internals.prototype = {};
	const protoMembers = proto;
	const initialized = protoMembers && /* @__PURE__ */ new WeakSet();
	function init(inst, def) {
		if (!inst._zod) {
			_zodDesc.value = new Internals(def);
			try {
				Object.defineProperty(inst, "_zod", _zodDesc);
			} finally {
				_zodDesc.value = void 0;
			}
		} else if (inst._zod.traits.has(name)) return;
		inst._zod.traits.add(name);
		initializer(inst, def);
		if (initialized) {
			const own = Object.getPrototypeOf(inst);
			const ctorProto = inst._zod.constr.prototype;
			let up = own;
			while (up && up !== ctorProto) up = Object.getPrototypeOf(up);
			const target = up ?? own;
			if (!initialized.has(target)) {
				initialized.add(target);
				members(target, protoMembers);
			}
		}
		const proto = _.prototype;
		for (const k in proto) {
			if (!Object.prototype.hasOwnProperty.call(proto, k)) continue;
			if (!(k in inst)) inst[k] = proto[k].bind(inst);
		}
	}
	const Parent = params?.Parent ?? Object;
	class Definition extends Parent {}
	Object.defineProperty(Definition, "name", { value: name });
	function _(def) {
		const inst = params?.Parent ? newError(Definition) : this;
		init(inst, def);
		const deferred = inst._zod.deferred;
		if (deferred) {
			for (const fn of deferred) fn();
			inst._zod.deferred = void 0;
		}
		const pp = globalThis.__zod_globalConfig?.postProcessor;
		if (pp) pp(inst);
		return inst;
	}
	Object.defineProperty(_, "init", { value: init });
	Object.defineProperty(_, Symbol.hasInstance, { value: (inst) => {
		if (params?.Parent && inst instanceof params.Parent) return true;
		return inst?._zod?.traits?.has(name);
	} });
	Object.defineProperty(_, "name", { value: name });
	return _;
}
var $ZodAsyncError = class extends Error {
	constructor() {
		super(`Encountered Promise during synchronous parse. Use .parseAsync() instead.`);
	}
};
(_a = globalThis).__zod_globalConfig ?? (_a.__zod_globalConfig = {});
var globalConfig = globalThis.__zod_globalConfig;
function config(newConfig) {
	if (newConfig) Object.assign(globalConfig, newConfig);
	return globalConfig;
}
// node_modules/zod/v4/core/errors.js
function _getMessage() {
	const internals = this._zod;
	internals.message ?? (internals.message = JSON.stringify(internals.def, jsonStringifyReplacer, 2));
	return internals.message;
}
function _setMessage(value) {
	this._zod.message = value;
}
var _messageDesc = {
	get: _getMessage,
	set: _setMessage,
	enumerable: true,
	configurable: true
};
var _issuesDesc = {
	value: void 0,
	enumerable: false
};
var _installedToString = /* @__PURE__ */ new WeakSet([Object.prototype, Error.prototype]);
var initializer = (inst, def) => {
	inst.name = "$ZodError";
	_issuesDesc.value = def;
	Object.defineProperty(inst, "issues", _issuesDesc);
	_issuesDesc.value = void 0;
	Object.defineProperty(inst, "message", _messageDesc);
	const proto = Object.getPrototypeOf(inst);
	if (!_installedToString.has(proto)) {
		_installedToString.add(proto);
		Object.defineProperty(proto, "toString", {
			configurable: true,
			enumerable: false,
			get() {
				const value = () => this.message;
				Object.defineProperty(this, "toString", {
					value,
					configurable: true,
					writable: true
				});
				return value;
			},
			set(value) {
				Object.defineProperty(this, "toString", {
					value,
					configurable: true,
					writable: true
				});
			}
		});
	}
};
var $ZodRealError = /* @__PURE__ */ $constructor("$ZodError", initializer, void 0, { Parent: Error });
// node_modules/zod/v4/core/parse.js
var _parse = (_Err) => {
	const fn = (schema, value, _ctx, _params) => {
		const ctx = _ctx ? {
			..._ctx,
			async: false
		} : { async: false };
		const result = schema._zod.run({
			value,
			issues: []
		}, ctx);
		if (result instanceof Promise) throw new $ZodAsyncError();
		if (result.issues.length) {
			const e = new ((_params?.Err) ?? _Err)(result.issues.map((iss) => finalizeIssue(iss, ctx, config())));
			captureStackTrace(e, _params?.callee ?? fn);
			throw e;
		}
		return result.value;
	};
	return fn;
};
var parse = /* @__PURE__*/ _parse($ZodRealError);
var _parseAsync = (_Err) => {
	const fn = async (schema, value, _ctx, params) => {
		const ctx = _ctx ? {
			..._ctx,
			async: true
		} : { async: true };
		let result = schema._zod.run({
			value,
			issues: []
		}, ctx);
		if (result instanceof Promise) result = await result;
		if (result.issues.length) {
			const e = new ((params?.Err) ?? _Err)(result.issues.map((iss) => finalizeIssue(iss, ctx, config())));
			captureStackTrace(e, params?.callee ?? fn);
			throw e;
		}
		return result.value;
	};
	return fn;
};
var parseAsync = /* @__PURE__*/ _parseAsync($ZodRealError);
var _safeParse = (_Err) => (schema, value, _ctx) => {
	const ctx = _ctx ? {
		..._ctx,
		async: false
	} : { async: false };
	const result = schema._zod.run({
		value,
		issues: []
	}, ctx);
	if (result instanceof Promise) throw new $ZodAsyncError();
	return result.issues.length ? failure(_Err, result.issues, ctx) : {
		success: true,
		data: result.value
	};
};
var safeParse = /* @__PURE__*/ _safeParse($ZodRealError);
function failure(Err, issues, ctx) {
	let error;
	return {
		success: false,
		get error() {
			if (!error) {
				error = new Err(issues.map((iss) => finalizeIssue(iss, ctx, config())));
				issues = void 0;
				ctx = void 0;
			}
			return error;
		},
		set error(e) {
			error = e;
			issues = void 0;
			ctx = void 0;
		}
	};
}
var _safeParseAsync = (_Err) => async (schema, value, _ctx) => {
	const ctx = _ctx ? {
		..._ctx,
		async: true
	} : { async: true };
	let result = schema._zod.run({
		value,
		issues: []
	}, ctx);
	if (result instanceof Promise) result = await result;
	return result.issues.length ? failure(_Err, result.issues, ctx) : {
		success: true,
		data: result.value
	};
};
var safeParseAsync = /* @__PURE__*/ _safeParseAsync($ZodRealError);
// node_modules/zod/v4/core/regexes.js
var anyString = /^[\s\S]{0,}$/;
var number$1 = /^-?\d+(?:\.\d+)?$/;
var boolean$1 = /^(?:true|false)$/i;
// node_modules/zod/v4/core/versions.js
var version = {
	major: 4,
	minor: 6,
	patch: 7
};
// node_modules/zod/v4/core/schemas.js
var $ZodType = /*@__PURE__*/ $constructor("$ZodType", (inst, def) => {
	var _a;
	inst ?? (inst = {});
	inst._zod.def = def;
	inst._zod.bag = inst._zod.bag || {};
	inst._zod.version = version;
	const defChecks = inst._zod.def.checks;
	const checks = inst._zod.traits.has("$ZodCheck") ? [inst, ...defChecks ?? []] : defChecks?.length ? [...defChecks] : [];
	for (const ch of checks) for (const fn of ch._zod.onattach) fn(inst);
	if (checks.length === 0) {
		(_a = inst._zod).deferred ?? (_a.deferred = []);
		inst._zod.deferred?.push(() => {
			inst._zod.run = inst._zod.parse;
		});
	} else {
		const runChecks = (payload, checks, ctx) => {
			if (payload.memo) return payload;
			let isAborted = aborted(payload);
			let asyncResult;
			for (const ch of checks) {
				if (ch._zod.def.when) {
					if (explicitlyAborted(payload)) continue;
					if (!ch._zod.def.when(payload)) continue;
				} else if (isAborted) continue;
				const currLen = payload.issues.length;
				const _ = ch._zod.check(payload);
				if (_ instanceof Promise && ctx?.async === false) throw new $ZodAsyncError();
				if (asyncResult || _ instanceof Promise) asyncResult = (asyncResult ?? Promise.resolve()).then(async () => {
					await _;
					if (payload.issues.length === currLen) return;
					attachSchema(payload.issues, currLen, inst);
					if (!isAborted) isAborted = aborted(payload, currLen);
				});
				else {
					if (payload.issues.length === currLen) continue;
					attachSchema(payload.issues, currLen, inst);
					if (!isAborted) isAborted = aborted(payload, currLen);
				}
			}
			if (asyncResult) return asyncResult.then(() => {
				return payload;
			});
			return payload;
		};
		const handleCanaryResult = (canary, payload, ctx) => {
			if (aborted(canary)) {
				canary.aborted = true;
				return canary;
			}
			const checkResult = runChecks(payload, checks, ctx);
			if (checkResult instanceof Promise) {
				if (ctx.async === false) throw new $ZodAsyncError();
				return checkResult.then((checkResult) => inst._zod.parse(checkResult, ctx));
			}
			return inst._zod.parse(checkResult, ctx);
		};
		inst._zod.run = (payload, ctx) => {
			if (ctx.skipChecks) return inst._zod.parse(payload, ctx);
			if (ctx.direction === "backward") {
				const canary = inst._zod.parse({
					value: payload.value,
					issues: []
				}, {
					...ctx,
					skipChecks: true
				});
				if (canary instanceof Promise) return canary.then((canary) => {
					return handleCanaryResult(canary, payload, ctx);
				});
				return handleCanaryResult(canary, payload, ctx);
			}
			const result = inst._zod.parse(payload, ctx);
			if (result instanceof Promise) {
				if (ctx.async === false) throw new $ZodAsyncError();
				return result.then((result) => runChecks(result, checks, ctx));
			}
			return runChecks(result, checks, ctx);
		};
	}
}, {
	get "~standard"() {
		return hide(this, "~standard", standardProps(this));
	},
	set "~standard"(value) {
		own(this, "~standard", value);
	}
});
/** The Standard Schema surface for `inst`. Shared so wrappers can extend it without forcing it. */
var toStandardResult = (r, ctx) => r.issues.length ? { issues: r.issues.map((iss) => finalizeIssue(iss, ctx, config())) } : { value: r.value };
async function validateAsync(inst, value) {
	const ctx = { async: true };
	return toStandardResult(await inst._zod.run({
		value,
		issues: []
	}, ctx), ctx);
}
function standardProps(inst) {
	return {
		validate: (value) => {
			const ctx = { async: false };
			try {
				const r = inst._zod.run({
					value,
					issues: []
				}, ctx);
				if (!(r instanceof Promise)) return toStandardResult(r, ctx);
			} catch (_) {}
			return validateAsync(inst, value);
		},
		vendor: "zod",
		version: 1
	};
}
var $ZodString = /*@__PURE__*/ $constructor("$ZodString", (inst, def) => {
	$ZodType.init(inst, def);
	inst._zod.pattern = def.pattern ?? anyString;
	inst._zod.parse = (payload, _) => {
		if (def.coerce) try {
			payload.value = String(payload.value);
		} catch (_) {}
		if (typeof payload.value === "string") return payload;
		payload.issues.push({
			expected: "string",
			code: "invalid_type",
			input: payload.value,
			inst
		});
		return payload;
	};
});
var $ZodNumber = /*@__PURE__*/ $constructor("$ZodNumber", (inst, def) => {
	$ZodType.init(inst, def);
	inst._zod.pattern = number$1;
	inst._zod.parse = (payload, _ctx) => {
		if (def.coerce) try {
			payload.value = Number(payload.value);
		} catch (_) {}
		const input = payload.value;
		if (typeof input === "number" && !Number.isNaN(input) && Number.isFinite(input)) return payload;
		const received = typeof input === "number" ? Number.isNaN(input) ? "NaN" : !Number.isFinite(input) ? String(input) : void 0 : void 0;
		payload.issues.push({
			expected: "number",
			code: "invalid_type",
			input,
			inst,
			...received ? { received } : {}
		});
		return payload;
	};
});
var $ZodBoolean = /*@__PURE__*/ $constructor("$ZodBoolean", (inst, def) => {
	$ZodType.init(inst, def);
	inst._zod.pattern = boolean$1;
	inst._zod.parse = (payload, _ctx) => {
		if (def.coerce) try {
			payload.value = Boolean(payload.value);
		} catch (_) {}
		const input = payload.value;
		if (typeof input === "boolean") return payload;
		payload.issues.push({
			expected: "boolean",
			code: "invalid_type",
			input,
			inst
		});
		return payload;
	};
});
function capSize(inst, size) {
	const caps = sizeCaps(inst._zod.def.checks);
	if (!caps.length) return;
	const cap = Math.min(...caps.map((c) => c[0]));
	const parse = inst._zod.parse;
	inst._zod.parse = (payload, ctx) => {
		const n = size(payload.value);
		if (n > cap && !ctx?.skipChecks && ctx?.direction !== "backward") {
			for (const [max, ch] of sizeCaps(inst._zod.def.checks)) if (n > max && ch._zod.def.when(payload)) {
				const start = payload.issues.length;
				ch._zod.check(payload);
				payload.issues[start].continue = false;
				attachSchema(payload.issues, start, inst);
				return payload;
			}
		}
		return parse(payload, ctx);
	};
}
var arraySize = (input) => Array.isArray(input) ? input.length : -1;
function handleArrayResult(result, final, index) {
	if (result.issues.length) final.issues.push(...prefixIssues(index, result.issues));
	final.value[index] = result.value;
}
var $ZodArray = /*@__PURE__*/ $constructor("$ZodArray", (inst, def) => {
	$ZodType.init(inst, def);
	const memo = globalConfig.memoizer;
	memo?.attach(inst);
	inst._zod.parse = (payload, ctx) => {
		const input = payload.value;
		if (!Array.isArray(input)) {
			payload.issues.push({
				expected: "array",
				code: "invalid_type",
				input,
				inst
			});
			return payload;
		}
		payload.value = memo ? memo.alloc(inst, payload, Array(input.length), ctx) : Array(input.length);
		const proms = [];
		const abortEarly = ctx?.abortEarly;
		for (let i = 0; i < input.length; i++) {
			const item = input[i];
			const result = def.element._zod.run({
				value: item,
				issues: []
			}, ctx);
			if (result instanceof Promise) proms.push(result.then((result) => handleArrayResult(result, payload, i)));
			else {
				handleArrayResult(result, payload, i);
				if (abortEarly && result.issues.length !== 0 && aborted(result)) break;
			}
		}
		if (proms.length) return Promise.all(proms).then(() => payload);
		return payload;
	};
	capSize(inst, arraySize);
});
function handlePropertyResult(result, final, key, input, optin, optout) {
	const isPresent = key in input;
	const isOptionalOut = optout === "optional";
	if (!isPresent && isOptionalOut && optin === "optional") return;
	if (result.issues.length) {
		if (optin !== void 0 && isOptionalOut && !isPresent) return;
		final.issues.push(...prefixIssues(key, result.issues));
	}
	if (!isPresent && optin === void 0) {
		if (!result.issues.length) final.issues.push({
			code: "invalid_type",
			expected: "nonoptional",
			input: void 0,
			path: [key]
		});
		return;
	}
	if (result.value === void 0) {
		if (isPresent || optin === "defaulted" && !isOptionalOut) final.value[key] = void 0;
	} else final.value[key] = result.value;
}
var NO_SYMBOL_KEYS = [];
function normalizeDef(def) {
	const keys = Object.keys(def.shape);
	const ownSymbols = Object.getOwnPropertySymbols(def.shape);
	const symbolKeys = ownSymbols.length ? ownSymbols : NO_SYMBOL_KEYS;
	const allKeys = symbolKeys.length ? [...keys, ...symbolKeys] : keys;
	for (const k of allKeys) if (!def.shape?.[k]?._zod?.traits?.has("$ZodType")) throw new Error(`Invalid element at key "${String(k)}": expected a Zod schema`);
	const okeys = optionalKeys(def.shape);
	return {
		...def,
		allKeys,
		symbolKeys,
		keySet: new Set(keys),
		numKeys: keys.length,
		optionalKeys: new Set(okeys)
	};
}
function handleCatchall(proms, input, payload, ctx, def, inst, abortEarly) {
	const unrecognized = [];
	const keySet = def.keySet;
	const _catchall = def.catchall._zod;
	const t = _catchall.def.type;
	const optin = _catchall.optin;
	const optout = _catchall.optout;
	let seen = 0;
	for (const key in input) {
		if (abortEarly && payload.issues.length !== seen) {
			if (aborted(payload, seen)) break;
			seen = payload.issues.length;
		}
		if (keySet.has(key)) continue;
		if (key === "__proto__") {
			if (t === "never") unrecognized.push(key);
			continue;
		}
		if (t === "never") {
			unrecognized.push(key);
			continue;
		}
		const r = _catchall.run({
			value: input[key],
			issues: []
		}, ctx);
		if (r instanceof Promise) proms.push(r.then((r) => handlePropertyResult(r, payload, key, input, optin, optout)));
		else handlePropertyResult(r, payload, key, input, optin, optout);
	}
	if (unrecognized.length) payload.issues.push({
		code: "unrecognized_keys",
		keys: unrecognized,
		input,
		inst,
		continue: true
	});
	if (!proms.length) return payload;
	return Promise.all(proms).then(() => {
		return payload;
	});
}
var $ZodObject = /*@__PURE__*/ $constructor("$ZodObject", (inst, def) => {
	$ZodType.init(inst, def);
	const desc = Object.getOwnPropertyDescriptor(def, "shape");
	const sh = desc?.get ? desc.get.raw : def.shape ?? {};
	if (sh) {
		const get = () => {
			const newSh = { ...sh };
			Object.defineProperty(def, "shape", { value: newSh });
			get.raw = newSh;
			return newSh;
		};
		get.raw = sh;
		Object.defineProperty(def, "shape", { get });
	}
	const _normalized = cached(() => normalizeDef(def));
	defineLazyInternal(inst, "propValues", (zod) => {
		const shape = zod.def.shape;
		const propValues = {};
		for (const key in shape) {
			const field = shape[key]._zod;
			if (field.values) {
				if (!Object.prototype.hasOwnProperty.call(propValues, key)) assignProp(propValues, key, /* @__PURE__ */ new Set());
				for (const v of field.values) propValues[key].add(v);
				if (field.optin !== void 0) propValues[key].add(void 0);
			}
		}
		return propValues;
	});
	const isObject$1 = isObject;
	const catchall = def.catchall;
	let value;
	const memo = globalConfig.memoizer;
	memo?.attach(inst);
	inst._zod.parse = (payload, ctx) => {
		value ?? (value = _normalized.value);
		const input = payload.value;
		if (!isObject$1(input)) {
			payload.issues.push({
				expected: "object",
				code: "invalid_type",
				input,
				inst
			});
			return payload;
		}
		payload.value = memo ? memo.alloc(inst, payload, {}, ctx) : {};
		const proms = [];
		const shape = value.shape;
		const abortEarly = ctx?.abortEarly;
		let seen = payload.issues.length;
		for (const key of value.allKeys) {
			if (abortEarly && payload.issues.length !== seen) {
				if (aborted(payload, seen)) break;
				seen = payload.issues.length;
			}
			if (key === "__proto__") continue;
			const el = shape[key];
			const optin = el._zod.optin;
			const optout = el._zod.optout;
			const r = el._zod.run({
				value: input[key],
				issues: []
			}, ctx);
			if (r instanceof Promise) proms.push(r.then((r) => handlePropertyResult(r, payload, key, input, optin, optout)));
			else handlePropertyResult(r, payload, key, input, optin, optout);
		}
		if (!catchall) return proms.length ? Promise.all(proms).then(() => payload) : payload;
		return handleCatchall(proms, input, payload, ctx, _normalized.value, inst, abortEarly === true);
	};
});
function handleUnionResults(results, final, inst, ctx) {
	for (const result of results) if (result.issues.length === 0) {
		final.value = result.value;
		return final;
	}
	const nonaborted = results.filter((r) => !aborted(r));
	if (nonaborted.length === 1) {
		final.value = nonaborted[0].value;
		return nonaborted[0];
	}
	final.issues.push({
		code: "invalid_union",
		input: final.value,
		inst,
		errors: results.map((result) => result.issues.map((iss) => finalizeIssue(iss, ctx, config())))
	});
	return final;
}
var $ZodUnion = /*@__PURE__*/ $constructor("$ZodUnion", (inst, def) => {
	$ZodType.init(inst, def);
	defineLazyInternal(inst, "optin", (zod) => zod.def.options.some((o) => o._zod.optin === "defaulted") ? "defaulted" : zod.def.options.some((o) => o._zod.optin !== void 0) ? "optional" : void 0);
	defineLazyInternal(inst, "optout", (zod) => zod.def.options.some((o) => o._zod.optout === "optional") ? "optional" : void 0);
	defineLazyInternal(inst, "values", (zod) => {
		if (zod.def.options.every((o) => o._zod.values)) return new Set(zod.def.options.flatMap((option) => Array.from(option._zod.values)));
	});
	defineLazyInternal(inst, "pattern", (zod) => {
		if (zod.def.options.every((o) => o._zod.pattern)) {
			const patterns = zod.def.options.map((o) => o._zod.pattern);
			return new RegExp(`^(${patterns.map((p) => cleanRegex(p.source)).join("|")})$`);
		}
	});
	const first = def.options.length === 1 ? def.options[0]._zod.run : null;
	inst._zod.parse = (payload, ctx) => {
		if (first) return first(payload, ctx);
		let async = false;
		const results = [];
		for (const option of def.options) {
			const result = option._zod.run({
				value: payload.value,
				issues: []
			}, ctx);
			if (result instanceof Promise) {
				results.push(result);
				async = true;
			} else {
				if (result.issues.length === 0) return result;
				results.push(result);
			}
		}
		if (!async) return handleUnionResults(results, payload, inst, ctx);
		return Promise.all(results).then((results) => {
			return handleUnionResults(results, payload, inst, ctx);
		});
	};
});
var $ZodLiteral = /*@__PURE__*/ $constructor("$ZodLiteral", (inst, def) => {
	$ZodType.init(inst, def);
	const values = new Set(def.values);
	inst._zod.values = values;
	defineLazyInternal(inst, "pattern", (zod) => {
		const vals = zod.def.values;
		return new RegExp(vals.length ? `^(${vals.map((o) => typeof o === "string" ? escapeRegex(o) : o ? escapeRegex(o.toString()) : String(o)).join("|")})$` : "^[^\\s\\S]$");
	});
	inst._zod.parse = (payload, _ctx) => {
		const input = payload.value;
		if (values.has(input)) return payload;
		payload.issues.push({
			code: "invalid_value",
			values: def.values,
			input,
			inst
		});
		return payload;
	};
});
function handleOptionalResult(payload, result) {
	payload.value = result.issues.length ? void 0 : result.value;
	return payload;
}
var $ZodOptional = /*@__PURE__*/ $constructor("$ZodOptional", (inst, def) => {
	$ZodType.init(inst, def);
	defineLazyInternal(inst, "optin", (zod) => zod.def.innerType._zod.optin === "defaulted" ? "defaulted" : "optional");
	inst._zod.optout = "optional";
	defineLazyInternal(inst, "values", (zod) => {
		const values = zod.def.innerType._zod.values;
		return values ? /* @__PURE__ */ new Set([...values, void 0]) : void 0;
	});
	defineLazyInternal(inst, "pattern", (zod) => {
		const pattern = zod.def.innerType._zod.pattern;
		return pattern ? new RegExp(`^(${cleanRegex(pattern.source)})?$`) : void 0;
	});
	inst._zod.parse = (payload, ctx) => {
		if (payload.value === void 0) {
			if (def.innerType._zod.optin !== "defaulted") return payload;
			const result = def.innerType._zod.run({
				value: payload.value,
				issues: []
			}, ctx);
			if (result instanceof Promise) return result.then((result) => handleOptionalResult(payload, result));
			return handleOptionalResult(payload, result);
		}
		return def.innerType._zod.run(payload, ctx);
	};
});
var $ZodLazy = /*@__PURE__*/ $constructor("$ZodLazy", (inst, def) => {
	$ZodType.init(inst, def);
	defineLazy(inst._zod, "innerType", () => {
		const d = def;
		if (!d._cachedInner) d._cachedInner = def.getter();
		return d._cachedInner;
	});
	defineLazyInternal(inst, "pattern", (zod) => zod.innerType?._zod?.pattern);
	defineLazyInternal(inst, "propValues", (zod) => zod.innerType?._zod?.propValues);
	defineLazyInternal(inst, "optin", (zod) => zod.innerType?._zod?.optin ?? void 0);
	defineLazyInternal(inst, "optout", (zod) => zod.innerType?._zod?.optout ?? void 0);
	inst._zod.parse = (payload, ctx) => {
		return inst._zod.innerType._zod.run(payload, ctx);
	};
});
// node_modules/zod/v4/core/api.js
function snapshotChecks(def) {
	if (def.checks) def.checks = [...def.checks];
	return def;
}
// @__NO_SIDE_EFFECTS__
function _string(Class, params) {
	return new Class(snapshotChecks({
		type: "string",
		...normalizeParams(params)
	}));
}
// @__NO_SIDE_EFFECTS__
function _number(Class, params) {
	return new Class(snapshotChecks({
		type: "number",
		checks: [],
		...normalizeParams(params)
	}));
}
// @__NO_SIDE_EFFECTS__
function _boolean(Class, params) {
	return new Class({
		type: "boolean",
		...normalizeParams(params)
	});
}
// node_modules/zod/v4/mini/schemas.js
var ZodMiniType = /*@__PURE__*/ $constructor("ZodMiniType", (inst, def) => {
	if (!inst._zod) throw new Error("Uninitialized schema in ZodMiniType.");
	$ZodType.init(inst, def);
	inst.def = def;
	inst.type = def.type;
}, {
	get with() {
		return this.check;
	},
	set with(value) {
		own(this, "with", value);
	},
	parse(data, params) {
		return parse(this, data, params, { callee: this.parse });
	},
	parseAsync(data, params) {
		return parseAsync(this, data, params, { callee: this.parseAsync });
	},
	safeParse(data, params) {
		return safeParse(this, data, params);
	},
	safeParseAsync(data, params) {
		return safeParseAsync(this, data, params);
	},
	check(...checks) {
		const def = this.def;
		return this.clone({
			...def,
			checks: [...def.checks ?? [], ...checks.map((ch) => typeof ch === "function" ? { _zod: {
				check: ch,
				def: { check: "custom" },
				onattach: []
			} } : ch)]
		}, { parent: true });
	},
	clone(_def, params) {
		return clone(this, _def, params);
	},
	brand() {
		return this;
	},
	register(reg, meta) {
		reg.add(this, meta);
		return this;
	},
	apply(fn, ...args) {
		return args.length === 0 ? fn(this) : fn(this, ...args);
	}
});
var ZodMiniString = /*@__PURE__*/ $constructor("ZodMiniString", (inst, def) => {
	$ZodString.init(inst, def);
	ZodMiniType.init(inst, def);
});
// @__NO_SIDE_EFFECTS__
function string(params) {
	return /* @__PURE__ */ _string(ZodMiniString, params);
}
var ZodMiniNumber = /*@__PURE__*/ $constructor("ZodMiniNumber", (inst, def) => {
	$ZodNumber.init(inst, def);
	ZodMiniType.init(inst, def);
});
// @__NO_SIDE_EFFECTS__
function number(params) {
	return /* @__PURE__ */ _number(ZodMiniNumber, params);
}
var ZodMiniBoolean = /*@__PURE__*/ $constructor("ZodMiniBoolean", (inst, def) => {
	$ZodBoolean.init(inst, def);
	ZodMiniType.init(inst, def);
});
// @__NO_SIDE_EFFECTS__
function boolean(params) {
	return /* @__PURE__ */ _boolean(ZodMiniBoolean, params);
}
var ZodMiniArray = /*@__PURE__*/ $constructor("ZodMiniArray", (inst, def) => {
	$ZodArray.init(inst, def);
	ZodMiniType.init(inst, def);
});
// @__NO_SIDE_EFFECTS__
function array(element, params) {
	return new ZodMiniArray({
		type: "array",
		element,
		...normalizeParams(params)
	});
}
var ZodMiniObject = /*@__PURE__*/ $constructor("ZodMiniObject", (inst, def) => {
	$ZodObject.init(inst, def);
	ZodMiniType.init(inst, def);
	installLazyProp(inst, "shape", (self) => self._zod.def.shape, false);
});
// @__NO_SIDE_EFFECTS__
function object(shape, params) {
	return new ZodMiniObject({
		type: "object",
		shape: shape ?? {},
		...normalizeParams(params)
	});
}
var ZodMiniUnion = /*@__PURE__*/ $constructor("ZodMiniUnion", (inst, def) => {
	$ZodUnion.init(inst, def);
	ZodMiniType.init(inst, def);
});
// @__NO_SIDE_EFFECTS__
function union(options, params) {
	return new ZodMiniUnion({
		type: "union",
		options,
		...normalizeParams(params)
	});
}
var ZodMiniLiteral = /*@__PURE__*/ $constructor("ZodMiniLiteral", (inst, def) => {
	$ZodLiteral.init(inst, def);
	ZodMiniType.init(inst, def);
});
// @__NO_SIDE_EFFECTS__
function literal(value, params) {
	return new ZodMiniLiteral({
		type: "literal",
		values: Array.isArray(value) ? value : [value],
		...normalizeParams(params)
	});
}
var ZodMiniOptional = /*@__PURE__*/ $constructor("ZodMiniOptional", (inst, def) => {
	$ZodOptional.init(inst, def);
	ZodMiniType.init(inst, def);
});
// @__NO_SIDE_EFFECTS__
function optional(innerType) {
	return new ZodMiniOptional({
		type: "optional",
		innerType
	});
}
var ZodMiniLazy = /*@__PURE__*/ $constructor("ZodMiniLazy", (inst, def) => {
	$ZodLazy.init(inst, def);
	ZodMiniType.init(inst, def);
});
// @__NO_SIDE_EFFECTS__
function _lazy(getter) {
	return new ZodMiniLazy({
		type: "lazy",
		getter
	});
}
// node_modules/@elgato/utils/dist/lists/option.js
/**
* Serializable structure that represents an option.
*/
var Option = /* @__PURE__ */ object({
	type: /* @__PURE__ */ literal("option"),
	disabled: /* @__PURE__ */ optional(/* @__PURE__ */ boolean()),
	label: /* @__PURE__ */ string(),
	value: /* @__PURE__ */ union([
		/* @__PURE__ */ boolean(),
		/* @__PURE__ */ number(),
		/* @__PURE__ */ string()
	])
});
// node_modules/@elgato/utils/dist/lists/option-group.js
/**
* Serializable structure that represents a group of options.
*/
var OptionGroup = /* @__PURE__ */ object({
	type: /* @__PURE__ */ literal("option-group"),
	disabled: /* @__PURE__ */ optional(/* @__PURE__ */ boolean()),
	options: /* @__PURE__ */ _lazy(() => /* @__PURE__ */ array(/* @__PURE__ */ union([Option, OptionGroup]))),
	label: /* @__PURE__ */ string()
});
// node_modules/@elgato/schemas/dist/streamdeck/plugins/device-type.js
/**
* Stream Deck device types.
*/
var DeviceType;
(function(DeviceType) {
	/**
	* Stream Deck, comprised of 15 customizable LCD keys in a 5 x 3 layout.
	*/
	DeviceType[DeviceType["StreamDeck"] = 0] = "StreamDeck";
	/**
	* Stream Deck Mini, comprised of 6 customizable LCD keys in a 3 x 2 layout.
	*/
	DeviceType[DeviceType["StreamDeckMini"] = 1] = "StreamDeckMini";
	/**
	* Stream Deck XL, comprised of 32 customizable LCD keys in an 8 x 4 layout.
	*/
	DeviceType[DeviceType["StreamDeckXL"] = 2] = "StreamDeckXL";
	/**
	* Stream Deck Mobile, for iOS and Android.
	*/
	DeviceType[DeviceType["StreamDeckMobile"] = 3] = "StreamDeckMobile";
	/**
	* Corsair G Keys, available on select Corsair keyboards.
	*/
	DeviceType[DeviceType["CorsairGKeys"] = 4] = "CorsairGKeys";
	/**
	* Stream Deck Pedal, comprised of 3 customizable pedals.
	*/
	DeviceType[DeviceType["StreamDeckPedal"] = 5] = "StreamDeckPedal";
	/**
	* Corsair Voyager laptop, comprising 10 buttons in a horizontal line above the keyboard.
	*/
	DeviceType[DeviceType["CorsairVoyager"] = 6] = "CorsairVoyager";
	/**
	* Stream Deck +, comprised of 8 customizable LCD keys in a 4 x 2 layout, a touch strip, and 4 dials.
	*/
	DeviceType[DeviceType["StreamDeckPlus"] = 7] = "StreamDeckPlus";
	/**
	* SCUF controller G keys, available on select SCUF controllers, for example SCUF Envision.
	*/
	DeviceType[DeviceType["SCUFController"] = 8] = "SCUFController";
	/**
	* Stream Deck Neo, comprised of 8 customizable LCD keys in a 4 x 2 layout, an info bar, and 2 touch points for page navigation.
	*/
	DeviceType[DeviceType["StreamDeckNeo"] = 9] = "StreamDeckNeo";
	/**
	* Stream Deck Studio, comprised of 32 customizable LCD keys in a 16 x 2 layout, and 2 dials (1 on either side).
	*/
	DeviceType[DeviceType["StreamDeckStudio"] = 10] = "StreamDeckStudio";
	/**
	* Virtual Stream Deck, comprised of 1 to 64 action (on-screen) on a scalable canvas, with a maximum layout of 8 x 8.
	*/
	DeviceType[DeviceType["VirtualStreamDeck"] = 11] = "VirtualStreamDeck";
	/**
	* High-performance gaming keyboard, with a built-in Stream Deck comprised of 12 customizable LCD keys in a 3 x 4 layout, an LCD screen, and 2 dials.
	*/
	DeviceType[DeviceType["Galleon100SD"] = 12] = "Galleon100SD";
	/**
	* Stream Deck + XL, comprised of 36 customizable LCD keys in a 9 x 4 layout, a touch strip, and 6 dials.
	*/
	DeviceType[DeviceType["StreamDeckPlusXL"] = 13] = "StreamDeckPlusXL";
})(DeviceType || (DeviceType = {}));
// node_modules/@elgato/schemas/dist/streamdeck/plugins/layout/layout.js
/**
* List of available types that can be applied to `Bar` and `GBar` to determine their style.
*/
var BarSubType;
(function(BarSubType) {
	/**
	* Rectangle bar; the bar fills from left to right, determined by the `Bar.value`, similar to a standard progress bar.
	*/
	BarSubType[BarSubType["Rectangle"] = 0] = "Rectangle";
	/**
	* Rectangle bar; the bar fills outwards from the centre of the bar, determined by the `Bar.value`.
	* @example
	* // Value is 2, range is 1-10.
	* // [  ███     ]
	* @example
	* // Value is 10, range is 1-10.
	* // [     █████]
	*/
	BarSubType[BarSubType["DoubleRectangle"] = 1] = "DoubleRectangle";
	/**
	* Trapezoid bar, represented as a right-angle triangle; the bar fills from left to right, determined by the `Bar.value`, similar to a volume meter.
	*/
	BarSubType[BarSubType["Trapezoid"] = 2] = "Trapezoid";
	/**
	* Trapezoid bar, represented by two right-angle triangles; the bar fills outwards from the centre of the bar, determined by the `Bar.value`. See `BarSubType.DoubleRectangle`.
	*/
	BarSubType[BarSubType["DoubleTrapezoid"] = 3] = "DoubleTrapezoid";
	/**
	* Rounded rectangle bar; the bar fills from left to right, determined by the `Bar.value`, similar to a standard progress bar.
	*/
	BarSubType[BarSubType["Groove"] = 4] = "Groove";
})(BarSubType || (BarSubType = {}));
// node_modules/@streamdeck/core/dist/target.js
/**
* Defines the target of a request, i.e. whether the request should update the Stream Deck hardware, Stream Deck software (application), or both, when calling `setImage` and `setState`.
*/
var Target;
(function(Target) {
	/**
	* Hardware and software should be updated as part of the request.
	*/
	Target[Target["HardwareAndSoftware"] = 0] = "HardwareAndSoftware";
	/**
	* Hardware only should be updated as part of the request.
	*/
	Target[Target["Hardware"] = 1] = "Hardware";
	/**
	* Software only should be updated as part of the request.
	*/
	Target[Target["Software"] = 2] = "Software";
})(Target || (Target = {}));
// node_modules/@streamdeck/core/dist/registration/parameters.js
/**
* Defines the type of argument supplied by Stream Deck.
*/
var RegistrationParameter;
(function(RegistrationParameter) {
	/**
	* Identifies the argument that specifies the web socket port that Stream Deck is listening on.
	*/
	RegistrationParameter["Port"] = "-port";
	/**
	* Identifies the argument that supplies information about the Stream Deck and the plugin.
	*/
	RegistrationParameter["Info"] = "-info";
	/**
	* Identifies the argument that specifies the unique identifier that can be used when registering the plugin.
	*/
	RegistrationParameter["PluginUUID"] = "-pluginUUID";
	/**
	* Identifies the argument that specifies the event to be sent to Stream Deck as part of the registration procedure.
	*/
	RegistrationParameter["RegisterEvent"] = "-registerEvent";
})(RegistrationParameter || (RegistrationParameter = {}));
// node_modules/ws/lib/constants.js
var require_constants = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var BINARY_TYPES = [
		"nodebuffer",
		"arraybuffer",
		"fragments"
	];
	var hasBlob = typeof Blob !== "undefined";
	if (hasBlob) BINARY_TYPES.push("blob");
	module.exports = {
		BINARY_TYPES,
		CLOSE_TIMEOUT: 3e4,
		EMPTY_BUFFER: Buffer.alloc(0),
		GUID: "258EAFA5-E914-47DA-95CA-C5AB0DC85B11",
		hasBlob,
		kForOnEventAttribute: Symbol("kIsForOnEventAttribute"),
		kListener: Symbol("kListener"),
		kStatusCode: Symbol("status-code"),
		kWebSocket: Symbol("websocket"),
		NOOP: () => {}
	};
}));
// __vite-optional-peer-dep:bufferutil:ws
var __vite_optional_peer_dep_bufferutil_ws_exports = /* @__PURE__ */ __exportAll({ default: () => __vite_optional_peer_dep_bufferutil_ws_default });
var __vite_optional_peer_dep_bufferutil_ws_default;
var init___vite_optional_peer_dep_bufferutil_ws = __esmMin((() => {
	__vite_optional_peer_dep_bufferutil_ws_default = {};
	throw new Error(`Could not resolve "bufferutil" imported by "ws". Is it installed?`);
}));
// node_modules/ws/lib/buffer-util.js
var require_buffer_util = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var { websocketMask, websocketUnmask } = __require("http");
	var { types: { isAnyArrayBuffer } } = __require("util");
	var { EMPTY_BUFFER } = require_constants();
	var FastBuffer = Buffer[Symbol.species];
	/**
	* Merges an array of buffers into a new buffer.
	*
	* @param {Buffer[]} list The array of buffers to concat
	* @param {Number} totalLength The total length of buffers in the list
	* @return {Buffer} The resulting buffer
	* @public
	*/
	function concat(list, totalLength) {
		if (list.length === 0) return EMPTY_BUFFER;
		if (list.length === 1) return list[0];
		const target = Buffer.allocUnsafe(totalLength);
		let offset = 0;
		for (let i = 0; i < list.length; i++) {
			const buf = list[i];
			target.set(buf, offset);
			offset += buf.length;
		}
		if (offset < totalLength) return new FastBuffer(target.buffer, target.byteOffset, offset);
		return target;
	}
	/**
	* Merges an array of buffers into a new unpooled buffer.
	*
	* @param {Buffer[]} list The array of buffers to concat
	* @param {Number} totalLength The total length of buffers in the list
	* @return {Buffer} The resulting buffer
	* @public
	*/
	function concatSlow(list, totalLength) {
		if (list.length === 0) return EMPTY_BUFFER;
		if (list.length === 1) {
			const buf = list[0];
			if (buf.length === buf.buffer.byteLength) return buf;
			const target = Buffer.allocUnsafeSlow(buf.length);
			target.set(buf);
			return target;
		}
		const target = Buffer.allocUnsafeSlow(totalLength);
		let offset = 0;
		for (let i = 0; i < list.length; i++) {
			const buf = list[i];
			target.set(buf, offset);
			offset += buf.length;
		}
		if (offset < totalLength) return new FastBuffer(target.buffer, target.byteOffset, offset);
		return target;
	}
	/**
	* Masks a buffer using the given mask.
	*
	* @param {Buffer} source The buffer to mask
	* @param {Buffer} mask The mask to use
	* @param {Buffer} output The buffer where to store the result
	* @param {Number} offset The offset at which to start writing
	* @param {Number} length The number of bytes to mask.
	* @public
	*/
	function _mask(source, mask, output, offset, length) {
		for (let i = 0; i < length; i++) output[offset + i] = source[i] ^ mask[i & 3];
	}
	/**
	* Unmasks a buffer using the given mask.
	*
	* @param {Buffer} buffer The buffer to unmask
	* @param {Buffer} mask The mask to use
	* @public
	*/
	function _unmask(buffer, mask) {
		for (let i = 0; i < buffer.length; i++) buffer[i] ^= mask[i & 3];
	}
	/**
	* Converts a buffer to an `ArrayBuffer`.
	*
	* @param {Buffer} buf The buffer to convert
	* @return {ArrayBuffer} Converted buffer
	* @public
	*/
	function toArrayBuffer(buf) {
		if (buf.length === buf.buffer.byteLength) return buf.buffer;
		return buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.length);
	}
	/**
	* Converts `data` to a `Buffer`.
	*
	* @param {*} data The data to convert
	* @return {Buffer} The buffer
	* @throws {TypeError}
	* @public
	*/
	function toBuffer(data) {
		toBuffer.readOnly = true;
		if (Buffer.isBuffer(data)) return data;
		let buf;
		if (isAnyArrayBuffer(data)) buf = new FastBuffer(data);
		else if (ArrayBuffer.isView(data)) buf = new FastBuffer(data.buffer, data.byteOffset, data.byteLength);
		else {
			buf = Buffer.from(data);
			toBuffer.readOnly = false;
		}
		return buf;
	}
	module.exports = {
		concat,
		concatSlow,
		mask: _mask,
		toArrayBuffer,
		toBuffer,
		unmask: _unmask
	};
	/* istanbul ignore else */
	if (websocketMask) {
		module.exports.mask = function(source, mask, output, offset, length) {
			if (length < 24) _mask(source, mask, output, offset, length);
			else websocketMask(source, mask, output, offset, length);
		};
		module.exports.unmask = function(buffer, mask) {
			if (buffer.length < 24) _unmask(buffer, mask);
			else websocketUnmask(buffer, mask);
		};
	} else if (!process.env.WS_NO_BUFFER_UTIL) try {
		const bufferUtil = (init___vite_optional_peer_dep_bufferutil_ws(), __requireESM(__vite_optional_peer_dep_bufferutil_ws_exports));
		module.exports.mask = function(source, mask, output, offset, length) {
			if (length < 48) _mask(source, mask, output, offset, length);
			else bufferUtil.mask(source, mask, output, offset, length);
		};
		module.exports.unmask = function(buffer, mask) {
			if (buffer.length < 32) _unmask(buffer, mask);
			else bufferUtil.unmask(buffer, mask);
		};
	} catch (e) {}
}));
// node_modules/ws/lib/limiter.js
var require_limiter = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var kDone = Symbol("kDone");
	var kRun = Symbol("kRun");
	/**
	* A very simple job queue with adjustable concurrency. Adapted from
	* https://github.com/STRML/async-limiter
	*/
	var Limiter = class {
		/**
		* Creates a new `Limiter`.
		*
		* @param {Number} [concurrency=Infinity] The maximum number of jobs allowed
		*     to run concurrently
		*/
		constructor(concurrency) {
			this[kDone] = () => {
				this.pending--;
				this[kRun]();
			};
			this.concurrency = concurrency || 1e400;
			this.jobs = [];
			this.pending = 0;
		}
		/**
		* Adds a job to the queue.
		*
		* @param {Function} job The job to run
		* @public
		*/
		add(job) {
			this.jobs.push(job);
			this[kRun]();
		}
		/**
		* Removes a job from the queue and runs it if possible.
		*
		* @private
		*/
		[kRun]() {
			if (this.pending === this.concurrency) return;
			if (this.jobs.length) {
				const job = this.jobs.shift();
				this.pending++;
				job(this[kDone]);
			}
		}
	};
	module.exports = Limiter;
}));
// node_modules/ws/lib/permessage-deflate.js
var require_permessage_deflate = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var zlib = __require("zlib");
	var bufferUtil = require_buffer_util();
	var Limiter = require_limiter();
	var { kStatusCode, NOOP } = require_constants();
	var FastBuffer = Buffer[Symbol.species];
	var TRAILER = Buffer.from([
		0,
		0,
		255,
		255
	]);
	var kPerMessageDeflate = Symbol("permessage-deflate");
	var kTotalLength = Symbol("total-length");
	var kCallback = Symbol("callback");
	var kBuffers = Symbol("buffers");
	var windowBitsRegex = /^(?:[89]|1[0-5])$/;
	var zlibLimiter;
	/**
	* permessage-deflate implementation.
	*/
	var PerMessageDeflate = class {
		/**
		* Creates a PerMessageDeflate instance.
		*
		* @param {Object} [options] Configuration options
		* @param {(Boolean|Number)} [options.clientMaxWindowBits] Advertise support
		*     for, or request, a custom client window size
		* @param {Boolean} [options.clientNoContextTakeover=false] Advertise/
		*     acknowledge disabling of client context takeover
		* @param {Number} [options.concurrencyLimit=10] The number of concurrent
		*     calls to zlib
		* @param {Boolean} [options.isServer=false] Create the instance in either
		*     server or client mode
		* @param {Number} [options.maxPayload=0] The maximum allowed message length
		* @param {(Boolean|Number)} [options.serverMaxWindowBits] Request/confirm the
		*     use of a custom server window size
		* @param {Boolean} [options.serverNoContextTakeover=false] Request/accept
		*     disabling of server context takeover
		* @param {Number} [options.threshold=1024] Size (in bytes) below which
		*     messages should not be compressed if context takeover is disabled
		* @param {Object} [options.zlibDeflateOptions] Options to pass to zlib on
		*     deflate
		* @param {Object} [options.zlibInflateOptions] Options to pass to zlib on
		*     inflate
		*/
		constructor(options) {
			this._options = options || {};
			this._threshold = this._options.threshold !== void 0 ? this._options.threshold : 1024;
			this._maxPayload = this._options.maxPayload | 0;
			this._isServer = !!this._options.isServer;
			this._deflate = null;
			this._inflate = null;
			this.params = null;
			if (!zlibLimiter) zlibLimiter = new Limiter(this._options.concurrencyLimit !== void 0 ? this._options.concurrencyLimit : 10);
		}
		/**
		* @type {String}
		*/
		static get extensionName() {
			return "permessage-deflate";
		}
		/**
		* Create an extension negotiation offer.
		*
		* @return {Object} Extension parameters
		* @public
		*/
		offer() {
			const params = {};
			if (this._options.serverNoContextTakeover) params.server_no_context_takeover = true;
			if (this._options.clientNoContextTakeover) params.client_no_context_takeover = true;
			if (this._options.serverMaxWindowBits) params.server_max_window_bits = this._options.serverMaxWindowBits;
			if (this._options.clientMaxWindowBits) params.client_max_window_bits = this._options.clientMaxWindowBits;
			else if (this._options.clientMaxWindowBits == null) params.client_max_window_bits = true;
			return params;
		}
		/**
		* Accept an extension negotiation offer/response.
		*
		* @param {Array} configurations The extension negotiation offers/response
		* @return {Object} Accepted configuration
		* @public
		*/
		accept(configurations) {
			configurations = this.normalizeParams(configurations);
			this.params = this._isServer ? this.acceptAsServer(configurations) : this.acceptAsClient(configurations);
			return this.params;
		}
		/**
		* Releases all resources used by the extension.
		*
		* @public
		*/
		cleanup() {
			if (this._inflate) {
				this._inflate.close();
				this._inflate = null;
			}
			if (this._deflate) {
				const callback = this._deflate[kCallback];
				this._deflate.close();
				this._deflate = null;
				if (callback) callback(/* @__PURE__ */ new Error("The deflate stream was closed while data was being processed"));
			}
		}
		/**
		*  Accept an extension negotiation offer.
		*
		* @param {Array} offers The extension negotiation offers
		* @return {Object} Accepted configuration
		* @private
		*/
		acceptAsServer(offers) {
			const opts = this._options;
			const accepted = offers.find((params) => {
				if (opts.serverNoContextTakeover === false && params.server_no_context_takeover || params.server_max_window_bits && (opts.serverMaxWindowBits === false || typeof opts.serverMaxWindowBits === "number" && opts.serverMaxWindowBits > params.server_max_window_bits) || typeof opts.clientMaxWindowBits === "number" && (typeof params.client_max_window_bits === "number" ? opts.clientMaxWindowBits > params.client_max_window_bits : !params.client_max_window_bits)) return false;
				return true;
			});
			if (!accepted) throw new Error("None of the extension offers can be accepted");
			if (opts.serverNoContextTakeover) accepted.server_no_context_takeover = true;
			if (opts.clientNoContextTakeover) accepted.client_no_context_takeover = true;
			if (typeof opts.serverMaxWindowBits === "number") accepted.server_max_window_bits = opts.serverMaxWindowBits;
			if (typeof opts.clientMaxWindowBits === "number") accepted.client_max_window_bits = opts.clientMaxWindowBits;
			else if (accepted.client_max_window_bits === true || opts.clientMaxWindowBits === false) delete accepted.client_max_window_bits;
			return accepted;
		}
		/**
		* Accept the extension negotiation response.
		*
		* @param {Array} response The extension negotiation response
		* @return {Object} Accepted configuration
		* @private
		*/
		acceptAsClient(response) {
			if (response.length > 1) throw new Error("Multiple extension negotiation responses");
			const params = response[0];
			if (!params.client_no_context_takeover) {
				if (this._options.clientNoContextTakeover) params.client_no_context_takeover = true;
			} else if (this._options.clientNoContextTakeover === false) throw new Error("Unexpected parameter \"client_no_context_takeover\"");
			if (this._options.serverNoContextTakeover && !params.server_no_context_takeover) throw new Error("Missing parameter \"server_no_context_takeover\"");
			if (!params.client_max_window_bits) {
				if (typeof this._options.clientMaxWindowBits === "number") params.client_max_window_bits = this._options.clientMaxWindowBits;
			} else if (this._options.clientMaxWindowBits === false || typeof this._options.clientMaxWindowBits === "number" && params.client_max_window_bits > this._options.clientMaxWindowBits) throw new Error("Unexpected or invalid parameter \"client_max_window_bits\"");
			if (typeof this._options.serverMaxWindowBits === "number" && (!params.server_max_window_bits || params.server_max_window_bits > this._options.serverMaxWindowBits)) throw new Error("Missing or invalid parameter \"server_max_window_bits\"");
			return params;
		}
		/**
		* Normalize parameters.
		*
		* @param {Array} configurations The extension negotiation offers/response
		* @return {Array} The offers/response with normalized parameters
		* @private
		*/
		normalizeParams(configurations) {
			configurations.forEach((params) => {
				Object.keys(params).forEach((key) => {
					let value = params[key];
					if (value.length > 1) throw new Error(`Parameter "${key}" must have only a single value`);
					value = value[0];
					if (key === "client_max_window_bits") {
						if (value !== true) {
							if (!windowBitsRegex.test(value)) throw new TypeError(`Invalid value for parameter "${key}": ${value}`);
							value = +value;
						} else if (!this._isServer) throw new TypeError(`Invalid value for parameter "${key}": ${value}`);
					} else if (key === "server_max_window_bits") {
						if (!windowBitsRegex.test(value)) throw new TypeError(`Invalid value for parameter "${key}": ${value}`);
						value = +value;
					} else if (key === "client_no_context_takeover" || key === "server_no_context_takeover") {
						if (value !== true) throw new TypeError(`Invalid value for parameter "${key}": ${value}`);
					} else throw new Error(`Unknown parameter "${key}"`);
					params[key] = value;
				});
			});
			return configurations;
		}
		/**
		* Decompress data. Concurrency limited.
		*
		* @param {Buffer} data Compressed data
		* @param {Boolean} fin Specifies whether or not this is the last fragment
		* @param {Function} callback Callback
		* @public
		*/
		decompress(data, fin, callback) {
			zlibLimiter.add((done) => {
				this._decompress(data, fin, (err, result) => {
					done();
					callback(err, result);
				});
			});
		}
		/**
		* Compress data. Concurrency limited.
		*
		* @param {(Buffer|String)} data Data to compress
		* @param {Boolean} fin Specifies whether or not this is the last fragment
		* @param {Function} callback Callback
		* @public
		*/
		compress(data, fin, callback) {
			zlibLimiter.add((done) => {
				this._compress(data, fin, (err, result) => {
					done();
					callback(err, result);
				});
			});
		}
		/**
		* Decompress data.
		*
		* @param {Buffer} data Compressed data
		* @param {Boolean} fin Specifies whether or not this is the last fragment
		* @param {Function} callback Callback
		* @private
		*/
		_decompress(data, fin, callback) {
			const endpoint = this._isServer ? "client" : "server";
			if (!this._inflate) {
				const key = `${endpoint}_max_window_bits`;
				const windowBits = typeof this.params[key] !== "number" ? zlib.Z_DEFAULT_WINDOWBITS : this.params[key];
				this._inflate = zlib.createInflateRaw({
					...this._options.zlibInflateOptions,
					windowBits
				});
				this._inflate[kPerMessageDeflate] = this;
				this._inflate[kTotalLength] = 0;
				this._inflate[kBuffers] = [];
				this._inflate.on("error", inflateOnError);
				this._inflate.on("data", inflateOnData);
			}
			this._inflate[kCallback] = callback;
			this._inflate.write(data);
			if (fin) this._inflate.write(TRAILER);
			this._inflate.flush(() => {
				if (!this._inflate) return;
				const data = (fin ? bufferUtil.concat : bufferUtil.concatSlow)(this._inflate[kBuffers], this._inflate[kTotalLength]);
				if (this._inflate._readableState.endEmitted) {
					this._inflate.close();
					this._inflate = null;
				} else {
					this._inflate[kTotalLength] = 0;
					this._inflate[kBuffers] = [];
					if (fin && this.params[`${endpoint}_no_context_takeover`]) this._inflate.reset();
				}
				callback(null, data);
			});
		}
		/**
		* Compress data.
		*
		* @param {(Buffer|String)} data Data to compress
		* @param {Boolean} fin Specifies whether or not this is the last fragment
		* @param {Function} callback Callback
		* @private
		*/
		_compress(data, fin, callback) {
			const endpoint = this._isServer ? "server" : "client";
			if (!this._deflate) {
				const key = `${endpoint}_max_window_bits`;
				const windowBits = typeof this.params[key] !== "number" ? zlib.Z_DEFAULT_WINDOWBITS : this.params[key];
				this._deflate = zlib.createDeflateRaw({
					...this._options.zlibDeflateOptions,
					windowBits
				});
				this._deflate[kTotalLength] = 0;
				this._deflate[kBuffers] = [];
				this._deflate.on("data", deflateOnData);
			}
			this._deflate[kCallback] = callback;
			this._deflate.write(data);
			this._deflate.flush(zlib.Z_SYNC_FLUSH, () => {
				if (!this._deflate) return;
				let data = bufferUtil.concat(this._deflate[kBuffers], this._deflate[kTotalLength]);
				if (fin) data = new FastBuffer(data.buffer, data.byteOffset, data.length - 4);
				this._deflate[kCallback] = null;
				this._deflate[kTotalLength] = 0;
				this._deflate[kBuffers] = [];
				if (fin && this.params[`${endpoint}_no_context_takeover`]) this._deflate.reset();
				callback(null, data);
			});
		}
	};
	module.exports = PerMessageDeflate;
	/**
	* The listener of the `zlib.DeflateRaw` stream `'data'` event.
	*
	* @param {Buffer} chunk A chunk of data
	* @private
	*/
	function deflateOnData(chunk) {
		this[kBuffers].push(chunk);
		this[kTotalLength] += chunk.length;
	}
	/**
	* The listener of the `zlib.InflateRaw` stream `'data'` event.
	*
	* @param {Buffer} chunk A chunk of data
	* @private
	*/
	function inflateOnData(chunk) {
		this[kTotalLength] += chunk.length;
		if (this[kPerMessageDeflate]._maxPayload < 1 || this[kTotalLength] <= this[kPerMessageDeflate]._maxPayload) {
			this[kBuffers].push(chunk);
			return;
		}
		this.removeListener("data", inflateOnData);
		this.removeListener("error", inflateOnError);
		this.on("error", NOOP);
		this.close();
		this[kPerMessageDeflate]._inflate = null;
		const err = /* @__PURE__ */ new RangeError("Max payload size exceeded");
		err.code = "WS_ERR_UNSUPPORTED_MESSAGE_LENGTH";
		err[kStatusCode] = 1009;
		this[kCallback](err);
	}
	/**
	* The listener of the `zlib.InflateRaw` stream `'error'` event.
	*
	* @param {Error} err The emitted error
	* @private
	*/
	function inflateOnError(err) {
		this[kPerMessageDeflate]._inflate = null;
		err[kStatusCode] = 1007;
		this[kCallback](err);
	}
}));
// __vite-optional-peer-dep:utf-8-validate:ws
var __vite_optional_peer_dep_utf_8_validate_ws_exports = /* @__PURE__ */ __exportAll({ default: () => __vite_optional_peer_dep_utf_8_validate_ws_default });
var __vite_optional_peer_dep_utf_8_validate_ws_default;
var init___vite_optional_peer_dep_utf_8_validate_ws = __esmMin((() => {
	__vite_optional_peer_dep_utf_8_validate_ws_default = {};
	throw new Error(`Could not resolve "utf-8-validate" imported by "ws". Is it installed?`);
}));
// node_modules/ws/lib/validation.js
var require_validation = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var { isUtf8 } = __require("buffer");
	var { hasBlob } = require_constants();
	/**
	* Checks if a status code is allowed in a close frame.
	*
	* @param {Number} code The status code
	* @return {Boolean} `true` if the status code is valid, else `false`
	* @public
	*/
	function isValidStatusCode(code) {
		return code >= 1e3 && code <= 1014 && code !== 1004 && code !== 1005 && code !== 1006 || code >= 3e3 && code <= 4999;
	}
	/**
	* Checks if a given buffer contains only correct UTF-8.
	* Ported from https://www.cl.cam.ac.uk/%7Emgk25/ucs/utf8_check.c by
	* Markus Kuhn.
	*
	* @param {Buffer} buf The buffer to check
	* @return {Boolean} `true` if `buf` contains only correct UTF-8, else `false`
	* @public
	*/
	function _isValidUTF8(buf) {
		const len = buf.length;
		let i = 0;
		while (i < len) if ((buf[i] & 128) === 0) i++;
		else if ((buf[i] & 224) === 192) {
			if (i + 1 === len || (buf[i + 1] & 192) !== 128 || (buf[i] & 254) === 192) return false;
			i += 2;
		} else if ((buf[i] & 240) === 224) {
			if (i + 2 >= len || (buf[i + 1] & 192) !== 128 || (buf[i + 2] & 192) !== 128 || buf[i] === 224 && (buf[i + 1] & 224) === 128 || buf[i] === 237 && (buf[i + 1] & 224) === 160) return false;
			i += 3;
		} else if ((buf[i] & 248) === 240) {
			if (i + 3 >= len || (buf[i + 1] & 192) !== 128 || (buf[i + 2] & 192) !== 128 || (buf[i + 3] & 192) !== 128 || buf[i] === 240 && (buf[i + 1] & 240) === 128 || buf[i] === 244 && buf[i + 1] > 143 || buf[i] > 244) return false;
			i += 4;
		} else return false;
		return true;
	}
	/**
	* Determines whether a value is a `Blob`.
	*
	* @param {*} value The value to be tested
	* @return {Boolean} `true` if `value` is a `Blob`, else `false`
	* @private
	*/
	function isBlob(value) {
		return hasBlob && typeof value === "object" && typeof value.arrayBuffer === "function" && typeof value.type === "string" && typeof value.stream === "function" && (value[Symbol.toStringTag] === "Blob" || value[Symbol.toStringTag] === "File");
	}
	module.exports = {
		isBlob,
		isValidStatusCode,
		isValidUTF8: _isValidUTF8,
		tokenChars: [
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			1,
			0,
			1,
			1,
			1,
			1,
			1,
			0,
			0,
			1,
			1,
			0,
			1,
			1,
			0,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			0,
			0,
			0,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			1,
			0,
			1,
			0,
			1,
			0
		]
	};
	/* istanbul ignore else */
	if (isUtf8) module.exports.isValidUTF8 = function(buf) {
		return buf.length < 24 ? _isValidUTF8(buf) : isUtf8(buf);
	};
	else if (!process.env.WS_NO_UTF_8_VALIDATE) try {
		const isValidUTF8 = (init___vite_optional_peer_dep_utf_8_validate_ws(), __requireESM(__vite_optional_peer_dep_utf_8_validate_ws_exports));
		module.exports.isValidUTF8 = function(buf) {
			return buf.length < 32 ? _isValidUTF8(buf) : isValidUTF8(buf);
		};
	} catch (e) {}
}));
// node_modules/ws/lib/receiver.js
var require_receiver = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var { Writable } = __require("stream");
	var PerMessageDeflate = require_permessage_deflate();
	var { BINARY_TYPES, EMPTY_BUFFER, kStatusCode, kWebSocket } = require_constants();
	var { concat, toArrayBuffer, unmask } = require_buffer_util();
	var { isValidStatusCode, isValidUTF8 } = require_validation();
	var FastBuffer = Buffer[Symbol.species];
	var GET_INFO = 0;
	var GET_PAYLOAD_LENGTH_16 = 1;
	var GET_PAYLOAD_LENGTH_64 = 2;
	var GET_MASK = 3;
	var GET_DATA = 4;
	var INFLATING = 5;
	var DEFER_EVENT = 6;
	/**
	* HyBi Receiver implementation.
	*
	* @extends Writable
	*/
	var Receiver = class extends Writable {
		/**
		* Creates a Receiver instance.
		*
		* @param {Object} [options] Options object
		* @param {Boolean} [options.allowSynchronousEvents=true] Specifies whether
		*     any of the `'message'`, `'ping'`, and `'pong'` events can be emitted
		*     multiple times in the same tick
		* @param {String} [options.binaryType=nodebuffer] The type for binary data
		* @param {Object} [options.extensions] An object containing the negotiated
		*     extensions
		* @param {Boolean} [options.isServer=false] Specifies whether to operate in
		*     client or server mode
		* @param {Number} [options.maxBufferedChunks=0] The maximum number of
		*     buffered data chunks
		* @param {Number} [options.maxFragments=0] The maximum number of message
		*     fragments
		* @param {Number} [options.maxPayload=0] The maximum allowed message length
		* @param {Boolean} [options.skipUTF8Validation=false] Specifies whether or
		*     not to skip UTF-8 validation for text and close messages
		*/
		constructor(options = {}) {
			super();
			this._allowSynchronousEvents = options.allowSynchronousEvents !== void 0 ? options.allowSynchronousEvents : true;
			this._binaryType = options.binaryType || BINARY_TYPES[0];
			this._extensions = options.extensions || {};
			this._isServer = !!options.isServer;
			this._maxBufferedChunks = options.maxBufferedChunks | 0;
			this._maxFragments = options.maxFragments | 0;
			this._maxPayload = options.maxPayload | 0;
			this._skipUTF8Validation = !!options.skipUTF8Validation;
			this[kWebSocket] = void 0;
			this._bufferedBytes = 0;
			this._buffers = [];
			this._headIndex = 0;
			this._compressed = false;
			this._payloadLength = 0;
			this._mask = void 0;
			this._fragmented = 0;
			this._masked = false;
			this._fin = false;
			this._opcode = 0;
			this._totalPayloadLength = 0;
			this._messageLength = 0;
			this._numFragments = 0;
			this._fragments = [];
			this._errored = false;
			this._loop = false;
			this._state = GET_INFO;
		}
		/**
		* Implements `Writable.prototype._write()`.
		*
		* @param {Buffer} chunk The chunk of data to write
		* @param {String} encoding The character encoding of `chunk`
		* @param {Function} cb Callback
		* @private
		*/
		_write(chunk, encoding, cb) {
			if (this._errored || this._opcode === 8 && this._state === GET_INFO) {
				cb();
				return;
			}
			if (this._maxBufferedChunks > 0 && this._buffers.length >= this._maxBufferedChunks) {
				cb(this.createError(RangeError, "Too many buffered chunks", false, 1008, "WS_ERR_TOO_MANY_BUFFERED_PARTS"));
				return;
			}
			this._bufferedBytes += chunk.length;
			this._buffers.push(chunk);
			this.startLoop(cb);
		}
		/**
		* Consumes `n` bytes from the buffered data.
		*
		* @param {Number} n The number of bytes to consume
		* @return {Buffer} The consumed bytes
		* @private
		*/
		consume(n) {
			this._bufferedBytes -= n;
			const head = this._buffers[this._headIndex];
			if (n === head.length) {
				this._headIndex++;
				if (!this._fin && !this._compressed && this._state === GET_DATA && head.length !== head.buffer.byteLength) {
					const dst = Buffer.allocUnsafeSlow(n);
					dst.set(head);
					return dst;
				}
				return head;
			}
			if (n < head.length) {
				this._buffers[this._headIndex] = new FastBuffer(head.buffer, head.byteOffset + n, head.length - n);
				if (!this._fin && !this._compressed && this._state === GET_DATA) {
					const dst = Buffer.allocUnsafeSlow(n);
					dst.set(new Uint8Array(head.buffer, head.byteOffset, n));
					return dst;
				}
				return new FastBuffer(head.buffer, head.byteOffset, n);
			}
			let dst;
			if (!this._fin && !this._compressed && this._state === GET_DATA) dst = Buffer.allocUnsafeSlow(n);
			else dst = Buffer.allocUnsafe(n);
			do {
				const buf = this._buffers[this._headIndex];
				const offset = dst.length - n;
				if (n >= buf.length) {
					dst.set(buf, offset);
					this._headIndex++;
				} else {
					dst.set(new Uint8Array(buf.buffer, buf.byteOffset, n), offset);
					this._buffers[this._headIndex] = new FastBuffer(buf.buffer, buf.byteOffset + n, buf.length - n);
				}
				n -= buf.length;
			} while (n > 0);
			return dst;
		}
		/**
		* Flushes already consumed buffers.
		*
		* @private
		*/
		flushConsumedBuffers() {
			if (this._headIndex === 0) return;
			this._buffers.splice(0, this._headIndex);
			this._headIndex = 0;
		}
		/**
		* Starts the parsing loop.
		*
		* @param {Function} cb Callback
		* @private
		*/
		startLoop(cb) {
			this._loop = true;
			do
				switch (this._state) {
					case GET_INFO:
						this.getInfo(cb);
						break;
					case GET_PAYLOAD_LENGTH_16:
						this.getPayloadLength16(cb);
						break;
					case GET_PAYLOAD_LENGTH_64:
						this.getPayloadLength64(cb);
						break;
					case GET_MASK:
						this.getMask();
						break;
					case GET_DATA:
						this.getData(cb);
						break;
					case INFLATING:
					case DEFER_EVENT:
						this.flushConsumedBuffers();
						this._loop = false;
						return;
				}
			while (this._loop);
			this.flushConsumedBuffers();
			if (!this._errored) cb();
		}
		/**
		* Reads the first two bytes of a frame.
		*
		* @param {Function} cb Callback
		* @private
		*/
		getInfo(cb) {
			if (this._bufferedBytes < 2) {
				this._loop = false;
				return;
			}
			let buf = this._buffers[this._headIndex];
			if (buf.length > 2) {
				this._bufferedBytes -= 2;
				this._buffers[this._headIndex] = new FastBuffer(buf.buffer, buf.byteOffset + 2, buf.length - 2);
			} else buf = this.consume(2);
			if ((buf[0] & 48) !== 0) {
				cb(this.createError(RangeError, "RSV2 and RSV3 must be clear", true, 1002, "WS_ERR_UNEXPECTED_RSV_2_3"));
				return;
			}
			const compressed = (buf[0] & 64) === 64;
			if (compressed && !this._extensions[PerMessageDeflate.extensionName]) {
				cb(this.createError(RangeError, "RSV1 must be clear", true, 1002, "WS_ERR_UNEXPECTED_RSV_1"));
				return;
			}
			this._fin = (buf[0] & 128) === 128;
			this._opcode = buf[0] & 15;
			this._payloadLength = buf[1] & 127;
			if (this._opcode === 0) {
				if (compressed) {
					cb(this.createError(RangeError, "RSV1 must be clear", true, 1002, "WS_ERR_UNEXPECTED_RSV_1"));
					return;
				}
				if (!this._fragmented) {
					cb(this.createError(RangeError, "invalid opcode 0", true, 1002, "WS_ERR_INVALID_OPCODE"));
					return;
				}
				this._opcode = this._fragmented;
			} else if (this._opcode === 1 || this._opcode === 2) {
				if (this._fragmented) {
					cb(this.createError(RangeError, `invalid opcode ${this._opcode}`, true, 1002, "WS_ERR_INVALID_OPCODE"));
					return;
				}
				this._compressed = compressed;
			} else if (this._opcode > 7 && this._opcode < 11) {
				if (!this._fin) {
					cb(this.createError(RangeError, "FIN must be set", true, 1002, "WS_ERR_EXPECTED_FIN"));
					return;
				}
				if (compressed) {
					cb(this.createError(RangeError, "RSV1 must be clear", true, 1002, "WS_ERR_UNEXPECTED_RSV_1"));
					return;
				}
				if (this._payloadLength > 125 || this._opcode === 8 && this._payloadLength === 1) {
					cb(this.createError(RangeError, `invalid payload length ${this._payloadLength}`, true, 1002, "WS_ERR_INVALID_CONTROL_PAYLOAD_LENGTH"));
					return;
				}
			} else {
				cb(this.createError(RangeError, `invalid opcode ${this._opcode}`, true, 1002, "WS_ERR_INVALID_OPCODE"));
				return;
			}
			if (!this._fin && !this._fragmented) this._fragmented = this._opcode;
			this._masked = (buf[1] & 128) === 128;
			if (this._isServer) {
				if (!this._masked) {
					cb(this.createError(RangeError, "MASK must be set", true, 1002, "WS_ERR_EXPECTED_MASK"));
					return;
				}
			} else if (this._masked) {
				cb(this.createError(RangeError, "MASK must be clear", true, 1002, "WS_ERR_UNEXPECTED_MASK"));
				return;
			}
			if (this._payloadLength === 126) this._state = GET_PAYLOAD_LENGTH_16;
			else if (this._payloadLength === 127) this._state = GET_PAYLOAD_LENGTH_64;
			else this.haveLength(cb);
		}
		/**
		* Gets extended payload length (7+16).
		*
		* @param {Function} cb Callback
		* @private
		*/
		getPayloadLength16(cb) {
			if (this._bufferedBytes < 2) {
				this._loop = false;
				return;
			}
			this._payloadLength = this.consume(2).readUInt16BE(0);
			this.haveLength(cb);
		}
		/**
		* Gets extended payload length (7+64).
		*
		* @param {Function} cb Callback
		* @private
		*/
		getPayloadLength64(cb) {
			if (this._bufferedBytes < 8) {
				this._loop = false;
				return;
			}
			const buf = this.consume(8);
			const num = buf.readUInt32BE(0);
			if (num > Math.pow(2, 21) - 1) {
				cb(this.createError(RangeError, "Unsupported WebSocket frame: payload length > 2^53 - 1", false, 1009, "WS_ERR_UNSUPPORTED_DATA_PAYLOAD_LENGTH"));
				return;
			}
			this._payloadLength = num * Math.pow(2, 32) + buf.readUInt32BE(4);
			this.haveLength(cb);
		}
		/**
		* Payload length has been read.
		*
		* @param {Function} cb Callback
		* @private
		*/
		haveLength(cb) {
			if (this._payloadLength && this._opcode < 8) {
				this._totalPayloadLength += this._payloadLength;
				if (this._totalPayloadLength > this._maxPayload && this._maxPayload > 0) {
					cb(this.createError(RangeError, "Max payload size exceeded", false, 1009, "WS_ERR_UNSUPPORTED_MESSAGE_LENGTH"));
					return;
				}
			}
			if (this._masked) this._state = GET_MASK;
			else this._state = GET_DATA;
		}
		/**
		* Reads mask bytes.
		*
		* @private
		*/
		getMask() {
			if (this._bufferedBytes < 4) {
				this._loop = false;
				return;
			}
			this._mask = this.consume(4);
			this._state = GET_DATA;
		}
		/**
		* Reads data bytes.
		*
		* @param {Function} cb Callback
		* @private
		*/
		getData(cb) {
			let data = EMPTY_BUFFER;
			if (this._payloadLength) {
				if (this._bufferedBytes < this._payloadLength) {
					this._loop = false;
					return;
				}
				data = this.consume(this._payloadLength);
				if (this._masked && (this._mask[0] | this._mask[1] | this._mask[2] | this._mask[3]) !== 0) unmask(data, this._mask);
			}
			this._mask = void 0;
			if (this._opcode > 7) {
				this.controlMessage(data, cb);
				return;
			}
			if (this._maxFragments > 0 && ++this._numFragments > this._maxFragments) {
				cb(this.createError(RangeError, "Too many message fragments", false, 1008, "WS_ERR_TOO_MANY_BUFFERED_PARTS"));
				return;
			}
			if (this._compressed) {
				this._state = INFLATING;
				this.decompress(data, cb);
				return;
			}
			if (data.length) {
				this._messageLength = this._totalPayloadLength;
				this._fragments.push(data);
			}
			this.dataMessage(cb);
		}
		/**
		* Decompresses data.
		*
		* @param {Buffer} data Compressed data
		* @param {Function} cb Callback
		* @private
		*/
		decompress(data, cb) {
			this._extensions[PerMessageDeflate.extensionName].decompress(data, this._fin, (err, buf) => {
				if (err) return cb(err);
				if (buf.length) {
					this._messageLength += buf.length;
					if (this._messageLength > this._maxPayload && this._maxPayload > 0) {
						cb(this.createError(RangeError, "Max payload size exceeded", false, 1009, "WS_ERR_UNSUPPORTED_MESSAGE_LENGTH"));
						return;
					}
					this._fragments.push(buf);
				}
				this.dataMessage(cb);
				if (this._state === GET_INFO) this.startLoop(cb);
			});
		}
		/**
		* Handles a data message.
		*
		* @param {Function} cb Callback
		* @private
		*/
		dataMessage(cb) {
			if (!this._fin) {
				this._state = GET_INFO;
				return;
			}
			const messageLength = this._messageLength;
			const fragments = this._fragments;
			this._totalPayloadLength = 0;
			this._messageLength = 0;
			this._fragmented = 0;
			this._numFragments = 0;
			this._fragments = [];
			if (this._opcode === 2) {
				let data;
				if (this._binaryType === "nodebuffer") data = concat(fragments, messageLength);
				else if (this._binaryType === "arraybuffer") data = toArrayBuffer(concat(fragments, messageLength));
				else if (this._binaryType === "blob") data = new Blob(fragments);
				else data = fragments;
				if (this._allowSynchronousEvents) {
					this.emit("message", data, true);
					this._state = GET_INFO;
				} else {
					this._state = DEFER_EVENT;
					setImmediate(() => {
						this.emit("message", data, true);
						this._state = GET_INFO;
						this.startLoop(cb);
					});
				}
			} else {
				const buf = concat(fragments, messageLength);
				if (!this._skipUTF8Validation && !isValidUTF8(buf)) {
					cb(this.createError(Error, "invalid UTF-8 sequence", true, 1007, "WS_ERR_INVALID_UTF8"));
					return;
				}
				if (this._state === INFLATING || this._allowSynchronousEvents) {
					this.emit("message", buf, false);
					this._state = GET_INFO;
				} else {
					this._state = DEFER_EVENT;
					setImmediate(() => {
						this.emit("message", buf, false);
						this._state = GET_INFO;
						this.startLoop(cb);
					});
				}
			}
		}
		/**
		* Handles a control message.
		*
		* @param {Buffer} data Data to handle
		* @return {(Error|RangeError|undefined)} A possible error
		* @private
		*/
		controlMessage(data, cb) {
			if (this._opcode === 8) {
				if (data.length === 0) {
					this._loop = false;
					this.emit("conclude", 1005, EMPTY_BUFFER);
					this.end();
				} else {
					const code = data.readUInt16BE(0);
					if (!isValidStatusCode(code)) {
						cb(this.createError(RangeError, `invalid status code ${code}`, true, 1002, "WS_ERR_INVALID_CLOSE_CODE"));
						return;
					}
					const buf = new FastBuffer(data.buffer, data.byteOffset + 2, data.length - 2);
					if (!this._skipUTF8Validation && !isValidUTF8(buf)) {
						cb(this.createError(Error, "invalid UTF-8 sequence", true, 1007, "WS_ERR_INVALID_UTF8"));
						return;
					}
					this._loop = false;
					this.emit("conclude", code, buf);
					this.end();
				}
				this._state = GET_INFO;
				return;
			}
			if (this._allowSynchronousEvents) {
				this.emit(this._opcode === 9 ? "ping" : "pong", data);
				this._state = GET_INFO;
			} else {
				this._state = DEFER_EVENT;
				setImmediate(() => {
					this.emit(this._opcode === 9 ? "ping" : "pong", data);
					this._state = GET_INFO;
					this.startLoop(cb);
				});
			}
		}
		/**
		* Builds an error object.
		*
		* @param {function(new:Error|RangeError)} ErrorCtor The error constructor
		* @param {String} message The error message
		* @param {Boolean} prefix Specifies whether or not to add a default prefix to
		*     `message`
		* @param {Number} statusCode The status code
		* @param {String} errorCode The exposed error code
		* @return {(Error|RangeError)} The error
		* @private
		*/
		createError(ErrorCtor, message, prefix, statusCode, errorCode) {
			this._loop = false;
			this._errored = true;
			const err = new ErrorCtor(prefix ? `Invalid WebSocket frame: ${message}` : message);
			Error.captureStackTrace(err, this.createError);
			err.code = errorCode;
			err[kStatusCode] = statusCode;
			return err;
		}
	};
	module.exports = Receiver;
}));
// node_modules/ws/lib/sender.js
var require_sender = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var { Duplex } = __require("stream");
	var { randomFillSync } = __require("crypto");
	var { types: { isUint8Array } } = __require("util");
	var PerMessageDeflate = require_permessage_deflate();
	var { EMPTY_BUFFER, kWebSocket, NOOP } = require_constants();
	var { isBlob, isValidStatusCode } = require_validation();
	var { mask: applyMask, toBuffer } = require_buffer_util();
	var kByteLength = Symbol("kByteLength");
	var maskBuffer = Buffer.alloc(4);
	var RANDOM_POOL_SIZE = 8192;
	var randomPool;
	var randomPoolPointer = RANDOM_POOL_SIZE;
	var DEFAULT = 0;
	var DEFLATING = 1;
	var GET_BLOB_DATA = 2;
	module.exports = class Sender {
		/**
		* Creates a Sender instance.
		*
		* @param {Duplex} socket The connection socket
		* @param {Object} [extensions] An object containing the negotiated extensions
		* @param {Function} [generateMask] The function used to generate the masking
		*     key
		*/
		constructor(socket, extensions, generateMask) {
			this._extensions = extensions || {};
			if (generateMask) {
				this._generateMask = generateMask;
				this._maskBuffer = Buffer.alloc(4);
			}
			this._socket = socket;
			this._firstFragment = true;
			this._compress = false;
			this._bufferedBytes = 0;
			this._queue = [];
			this._state = DEFAULT;
			this.onerror = NOOP;
			this[kWebSocket] = void 0;
		}
		/**
		* Frames a piece of data according to the HyBi WebSocket protocol.
		*
		* @param {(Buffer|String)} data The data to frame
		* @param {Object} options Options object
		* @param {Boolean} [options.fin=false] Specifies whether or not to set the
		*     FIN bit
		* @param {Function} [options.generateMask] The function used to generate the
		*     masking key
		* @param {Boolean} [options.mask=false] Specifies whether or not to mask
		*     `data`
		* @param {Buffer} [options.maskBuffer] The buffer used to store the masking
		*     key
		* @param {Number} options.opcode The opcode
		* @param {Boolean} [options.readOnly=false] Specifies whether `data` can be
		*     modified
		* @param {Boolean} [options.rsv1=false] Specifies whether or not to set the
		*     RSV1 bit
		* @return {(Buffer|String)[]} The framed data
		* @public
		*/
		static frame(data, options) {
			let mask;
			let merge = false;
			let offset = 2;
			let skipMasking = false;
			if (options.mask) {
				mask = options.maskBuffer || maskBuffer;
				if (options.generateMask) options.generateMask(mask);
				else {
					if (randomPoolPointer === RANDOM_POOL_SIZE) {
						/* istanbul ignore else  */
						if (randomPool === void 0) randomPool = Buffer.alloc(RANDOM_POOL_SIZE);
						randomFillSync(randomPool, 0, RANDOM_POOL_SIZE);
						randomPoolPointer = 0;
					}
					mask[0] = randomPool[randomPoolPointer++];
					mask[1] = randomPool[randomPoolPointer++];
					mask[2] = randomPool[randomPoolPointer++];
					mask[3] = randomPool[randomPoolPointer++];
				}
				skipMasking = (mask[0] | mask[1] | mask[2] | mask[3]) === 0;
				offset = 6;
			}
			let dataLength;
			if (typeof data === "string") {
				if ((!options.mask || skipMasking) && options[kByteLength] !== void 0) dataLength = options[kByteLength];
				else {
					data = Buffer.from(data);
					dataLength = data.length;
				}
			} else {
				dataLength = data.length;
				merge = options.mask && options.readOnly && !skipMasking;
			}
			let payloadLength = dataLength;
			if (dataLength >= 65536) {
				offset += 8;
				payloadLength = 127;
			} else if (dataLength > 125) {
				offset += 2;
				payloadLength = 126;
			}
			const target = Buffer.allocUnsafe(merge ? dataLength + offset : offset);
			target[0] = options.fin ? options.opcode | 128 : options.opcode;
			if (options.rsv1) target[0] |= 64;
			target[1] = payloadLength;
			if (payloadLength === 126) target.writeUInt16BE(dataLength, 2);
			else if (payloadLength === 127) {
				target[2] = target[3] = 0;
				target.writeUIntBE(dataLength, 4, 6);
			}
			if (!options.mask) return dataLength ? [target, data] : [target];
			target[1] |= 128;
			target[offset - 4] = mask[0];
			target[offset - 3] = mask[1];
			target[offset - 2] = mask[2];
			target[offset - 1] = mask[3];
			if (!dataLength) return [target];
			if (skipMasking) return [target, data];
			if (merge) {
				applyMask(data, mask, target, offset, dataLength);
				return [target];
			}
			applyMask(data, mask, data, 0, dataLength);
			return [target, data];
		}
		/**
		* Sends a close message to the other peer.
		*
		* @param {Number} [code] The status code component of the body
		* @param {(String|Buffer)} [data] The message component of the body
		* @param {Boolean} [mask=false] Specifies whether or not to mask the message
		* @param {Function} [cb] Callback
		* @public
		*/
		close(code, data, mask, cb) {
			let buf;
			if (code === void 0) buf = EMPTY_BUFFER;
			else if (typeof code !== "number" || !isValidStatusCode(code)) throw new TypeError("First argument must be a valid error code number");
			else if (data === void 0 || !data.length) {
				buf = Buffer.allocUnsafe(2);
				buf.writeUInt16BE(code, 0);
			} else {
				const length = Buffer.byteLength(data);
				if (length > 123) throw new RangeError("The message must not be greater than 123 bytes");
				buf = Buffer.allocUnsafe(2 + length);
				buf.writeUInt16BE(code, 0);
				if (typeof data === "string") buf.write(data, 2);
				else if (isUint8Array(data)) buf.set(data, 2);
				else throw new TypeError("Second argument must be a string or a Uint8Array");
			}
			const options = {
				[kByteLength]: buf.length,
				fin: true,
				generateMask: this._generateMask,
				mask,
				maskBuffer: this._maskBuffer,
				opcode: 8,
				readOnly: false,
				rsv1: false
			};
			if (this._state !== DEFAULT) this.enqueue([
				this.dispatch,
				buf,
				false,
				options,
				cb
			]);
			else this.sendFrame(Sender.frame(buf, options), cb);
		}
		/**
		* Sends a ping message to the other peer.
		*
		* @param {*} data The message to send
		* @param {Boolean} [mask=false] Specifies whether or not to mask `data`
		* @param {Function} [cb] Callback
		* @public
		*/
		ping(data, mask, cb) {
			let byteLength;
			let readOnly;
			if (typeof data === "string") {
				byteLength = Buffer.byteLength(data);
				readOnly = false;
			} else if (isBlob(data)) {
				byteLength = data.size;
				readOnly = false;
			} else {
				data = toBuffer(data);
				byteLength = data.length;
				readOnly = toBuffer.readOnly;
			}
			if (byteLength > 125) throw new RangeError("The data size must not be greater than 125 bytes");
			const options = {
				[kByteLength]: byteLength,
				fin: true,
				generateMask: this._generateMask,
				mask,
				maskBuffer: this._maskBuffer,
				opcode: 9,
				readOnly,
				rsv1: false
			};
			if (isBlob(data)) {
				if (this._state !== DEFAULT) this.enqueue([
					this.getBlobData,
					data,
					false,
					options,
					cb
				]);
				else this.getBlobData(data, false, options, cb);
			} else if (this._state !== DEFAULT) this.enqueue([
				this.dispatch,
				data,
				false,
				options,
				cb
			]);
			else this.sendFrame(Sender.frame(data, options), cb);
		}
		/**
		* Sends a pong message to the other peer.
		*
		* @param {*} data The message to send
		* @param {Boolean} [mask=false] Specifies whether or not to mask `data`
		* @param {Function} [cb] Callback
		* @public
		*/
		pong(data, mask, cb) {
			let byteLength;
			let readOnly;
			if (typeof data === "string") {
				byteLength = Buffer.byteLength(data);
				readOnly = false;
			} else if (isBlob(data)) {
				byteLength = data.size;
				readOnly = false;
			} else {
				data = toBuffer(data);
				byteLength = data.length;
				readOnly = toBuffer.readOnly;
			}
			if (byteLength > 125) throw new RangeError("The data size must not be greater than 125 bytes");
			const options = {
				[kByteLength]: byteLength,
				fin: true,
				generateMask: this._generateMask,
				mask,
				maskBuffer: this._maskBuffer,
				opcode: 10,
				readOnly,
				rsv1: false
			};
			if (isBlob(data)) {
				if (this._state !== DEFAULT) this.enqueue([
					this.getBlobData,
					data,
					false,
					options,
					cb
				]);
				else this.getBlobData(data, false, options, cb);
			} else if (this._state !== DEFAULT) this.enqueue([
				this.dispatch,
				data,
				false,
				options,
				cb
			]);
			else this.sendFrame(Sender.frame(data, options), cb);
		}
		/**
		* Sends a data message to the other peer.
		*
		* @param {*} data The message to send
		* @param {Object} options Options object
		* @param {Boolean} [options.binary=false] Specifies whether `data` is binary
		*     or text
		* @param {Boolean} [options.compress=false] Specifies whether or not to
		*     compress `data`
		* @param {Boolean} [options.fin=false] Specifies whether the fragment is the
		*     last one
		* @param {Boolean} [options.mask=false] Specifies whether or not to mask
		*     `data`
		* @param {Function} [cb] Callback
		* @public
		*/
		send(data, options, cb) {
			const perMessageDeflate = this._extensions[PerMessageDeflate.extensionName];
			let opcode = options.binary ? 2 : 1;
			let rsv1 = options.compress;
			let byteLength;
			let readOnly;
			if (typeof data === "string") {
				byteLength = Buffer.byteLength(data);
				readOnly = false;
			} else if (isBlob(data)) {
				byteLength = data.size;
				readOnly = false;
			} else {
				data = toBuffer(data);
				byteLength = data.length;
				readOnly = toBuffer.readOnly;
			}
			if (this._firstFragment) {
				this._firstFragment = false;
				if (rsv1 && perMessageDeflate && perMessageDeflate.params[perMessageDeflate._isServer ? "server_no_context_takeover" : "client_no_context_takeover"]) rsv1 = byteLength >= perMessageDeflate._threshold;
				this._compress = rsv1;
			} else {
				rsv1 = false;
				opcode = 0;
			}
			if (options.fin) this._firstFragment = true;
			const opts = {
				[kByteLength]: byteLength,
				fin: options.fin,
				generateMask: this._generateMask,
				mask: options.mask,
				maskBuffer: this._maskBuffer,
				opcode,
				readOnly,
				rsv1
			};
			if (isBlob(data)) {
				if (this._state !== DEFAULT) this.enqueue([
					this.getBlobData,
					data,
					this._compress,
					opts,
					cb
				]);
				else this.getBlobData(data, this._compress, opts, cb);
			} else if (this._state !== DEFAULT) this.enqueue([
				this.dispatch,
				data,
				this._compress,
				opts,
				cb
			]);
			else this.dispatch(data, this._compress, opts, cb);
		}
		/**
		* Gets the contents of a blob as binary data.
		*
		* @param {Blob} blob The blob
		* @param {Boolean} [compress=false] Specifies whether or not to compress
		*     the data
		* @param {Object} options Options object
		* @param {Boolean} [options.fin=false] Specifies whether or not to set the
		*     FIN bit
		* @param {Function} [options.generateMask] The function used to generate the
		*     masking key
		* @param {Boolean} [options.mask=false] Specifies whether or not to mask
		*     `data`
		* @param {Buffer} [options.maskBuffer] The buffer used to store the masking
		*     key
		* @param {Number} options.opcode The opcode
		* @param {Boolean} [options.readOnly=false] Specifies whether `data` can be
		*     modified
		* @param {Boolean} [options.rsv1=false] Specifies whether or not to set the
		*     RSV1 bit
		* @param {Function} [cb] Callback
		* @private
		*/
		getBlobData(blob, compress, options, cb) {
			this._bufferedBytes += options[kByteLength];
			this._state = GET_BLOB_DATA;
			blob.arrayBuffer().then((arrayBuffer) => {
				if (this._socket.destroyed) {
					const err = /* @__PURE__ */ new Error("The socket was closed while the blob was being read");
					process.nextTick(callCallbacks, this, err, cb);
					return;
				}
				this._bufferedBytes -= options[kByteLength];
				const data = toBuffer(arrayBuffer);
				if (!compress) {
					this._state = DEFAULT;
					this.sendFrame(Sender.frame(data, options), cb);
					this.dequeue();
				} else this.dispatch(data, compress, options, cb);
			}).catch((err) => {
				process.nextTick(onError, this, err, cb);
			});
		}
		/**
		* Dispatches a message.
		*
		* @param {(Buffer|String)} data The message to send
		* @param {Boolean} [compress=false] Specifies whether or not to compress
		*     `data`
		* @param {Object} options Options object
		* @param {Boolean} [options.fin=false] Specifies whether or not to set the
		*     FIN bit
		* @param {Function} [options.generateMask] The function used to generate the
		*     masking key
		* @param {Boolean} [options.mask=false] Specifies whether or not to mask
		*     `data`
		* @param {Buffer} [options.maskBuffer] The buffer used to store the masking
		*     key
		* @param {Number} options.opcode The opcode
		* @param {Boolean} [options.readOnly=false] Specifies whether `data` can be
		*     modified
		* @param {Boolean} [options.rsv1=false] Specifies whether or not to set the
		*     RSV1 bit
		* @param {Function} [cb] Callback
		* @private
		*/
		dispatch(data, compress, options, cb) {
			if (!compress) {
				this.sendFrame(Sender.frame(data, options), cb);
				return;
			}
			const perMessageDeflate = this._extensions[PerMessageDeflate.extensionName];
			this._bufferedBytes += options[kByteLength];
			this._state = DEFLATING;
			perMessageDeflate.compress(data, options.fin, (_, buf) => {
				if (this._socket.destroyed) {
					const err = /* @__PURE__ */ new Error("The socket was closed while data was being compressed");
					callCallbacks(this, err, cb);
					return;
				}
				this._bufferedBytes -= options[kByteLength];
				this._state = DEFAULT;
				options.readOnly = false;
				this.sendFrame(Sender.frame(buf, options), cb);
				this.dequeue();
			});
		}
		/**
		* Executes queued send operations.
		*
		* @private
		*/
		dequeue() {
			while (this._state === DEFAULT && this._queue.length) {
				const params = this._queue.shift();
				this._bufferedBytes -= params[3][kByteLength];
				Reflect.apply(params[0], this, params.slice(1));
			}
		}
		/**
		* Enqueues a send operation.
		*
		* @param {Array} params Send operation parameters.
		* @private
		*/
		enqueue(params) {
			this._bufferedBytes += params[3][kByteLength];
			this._queue.push(params);
		}
		/**
		* Sends a frame.
		*
		* @param {(Buffer | String)[]} list The frame to send
		* @param {Function} [cb] Callback
		* @private
		*/
		sendFrame(list, cb) {
			if (list.length === 2) {
				this._socket.cork();
				this._socket.write(list[0]);
				this._socket.write(list[1], cb);
				this._socket.uncork();
			} else this._socket.write(list[0], cb);
		}
	};
	/**
	* Calls queued callbacks with an error.
	*
	* @param {Sender} sender The `Sender` instance
	* @param {Error} err The error to call the callbacks with
	* @param {Function} [cb] The first callback
	* @private
	*/
	function callCallbacks(sender, err, cb) {
		if (typeof cb === "function") cb(err);
		for (let i = 0; i < sender._queue.length; i++) {
			const params = sender._queue[i];
			const callback = params[params.length - 1];
			if (typeof callback === "function") callback(err);
		}
	}
	/**
	* Handles a `Sender` error.
	*
	* @param {Sender} sender The `Sender` instance
	* @param {Error} err The error
	* @param {Function} [cb] The first pending callback
	* @private
	*/
	function onError(sender, err, cb) {
		callCallbacks(sender, err, cb);
		sender.onerror(err);
	}
}));
// node_modules/ws/lib/event-target.js
var require_event_target = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var { kForOnEventAttribute, kListener } = require_constants();
	var kCode = Symbol("kCode");
	var kData = Symbol("kData");
	var kError = Symbol("kError");
	var kMessage = Symbol("kMessage");
	var kReason = Symbol("kReason");
	var kTarget = Symbol("kTarget");
	var kType = Symbol("kType");
	var kWasClean = Symbol("kWasClean");
	/**
	* Class representing an event.
	*/
	var Event = class {
		/**
		* Create a new `Event`.
		*
		* @param {String} type The name of the event
		* @throws {TypeError} If the `type` argument is not specified
		*/
		constructor(type) {
			this[kTarget] = null;
			this[kType] = type;
		}
		/**
		* @type {*}
		*/
		get target() {
			return this[kTarget];
		}
		/**
		* @type {String}
		*/
		get type() {
			return this[kType];
		}
	};
	Object.defineProperty(Event.prototype, "target", { enumerable: true });
	Object.defineProperty(Event.prototype, "type", { enumerable: true });
	/**
	* Class representing a close event.
	*
	* @extends Event
	*/
	var CloseEvent = class extends Event {
		/**
		* Create a new `CloseEvent`.
		*
		* @param {String} type The name of the event
		* @param {Object} [options] A dictionary object that allows for setting
		*     attributes via object members of the same name
		* @param {Number} [options.code=0] The status code explaining why the
		*     connection was closed
		* @param {String} [options.reason=''] A human-readable string explaining why
		*     the connection was closed
		* @param {Boolean} [options.wasClean=false] Indicates whether or not the
		*     connection was cleanly closed
		*/
		constructor(type, options = {}) {
			super(type);
			this[kCode] = options.code === void 0 ? 0 : options.code;
			this[kReason] = options.reason === void 0 ? "" : options.reason;
			this[kWasClean] = options.wasClean === void 0 ? false : options.wasClean;
		}
		/**
		* @type {Number}
		*/
		get code() {
			return this[kCode];
		}
		/**
		* @type {String}
		*/
		get reason() {
			return this[kReason];
		}
		/**
		* @type {Boolean}
		*/
		get wasClean() {
			return this[kWasClean];
		}
	};
	Object.defineProperty(CloseEvent.prototype, "code", { enumerable: true });
	Object.defineProperty(CloseEvent.prototype, "reason", { enumerable: true });
	Object.defineProperty(CloseEvent.prototype, "wasClean", { enumerable: true });
	/**
	* Class representing an error event.
	*
	* @extends Event
	*/
	var ErrorEvent = class extends Event {
		/**
		* Create a new `ErrorEvent`.
		*
		* @param {String} type The name of the event
		* @param {Object} [options] A dictionary object that allows for setting
		*     attributes via object members of the same name
		* @param {*} [options.error=null] The error that generated this event
		* @param {String} [options.message=''] The error message
		*/
		constructor(type, options = {}) {
			super(type);
			this[kError] = options.error === void 0 ? null : options.error;
			this[kMessage] = options.message === void 0 ? "" : options.message;
		}
		/**
		* @type {*}
		*/
		get error() {
			return this[kError];
		}
		/**
		* @type {String}
		*/
		get message() {
			return this[kMessage];
		}
	};
	Object.defineProperty(ErrorEvent.prototype, "error", { enumerable: true });
	Object.defineProperty(ErrorEvent.prototype, "message", { enumerable: true });
	/**
	* Class representing a message event.
	*
	* @extends Event
	*/
	var MessageEvent = class extends Event {
		/**
		* Create a new `MessageEvent`.
		*
		* @param {String} type The name of the event
		* @param {Object} [options] A dictionary object that allows for setting
		*     attributes via object members of the same name
		* @param {*} [options.data=null] The message content
		*/
		constructor(type, options = {}) {
			super(type);
			this[kData] = options.data === void 0 ? null : options.data;
		}
		/**
		* @type {*}
		*/
		get data() {
			return this[kData];
		}
	};
	Object.defineProperty(MessageEvent.prototype, "data", { enumerable: true });
	module.exports = {
		CloseEvent,
		ErrorEvent,
		Event,
		EventTarget: {
			/**
			* Register an event listener.
			*
			* @param {String} type A string representing the event type to listen for
			* @param {(Function|Object)} handler The listener to add
			* @param {Object} [options] An options object specifies characteristics about
			*     the event listener
			* @param {Boolean} [options.once=false] A `Boolean` indicating that the
			*     listener should be invoked at most once after being added. If `true`,
			*     the listener would be automatically removed when invoked.
			* @public
			*/
			addEventListener(type, handler, options = {}) {
				for (const listener of this.listeners(type)) if (!options[kForOnEventAttribute] && listener[kListener] === handler && !listener[kForOnEventAttribute]) return;
				let wrapper;
				if (type === "message") wrapper = function onMessage(data, isBinary) {
					const event = new MessageEvent("message", { data: isBinary ? data : data.toString() });
					event[kTarget] = this;
					callListener(handler, this, event);
				};
				else if (type === "close") wrapper = function onClose(code, message) {
					const event = new CloseEvent("close", {
						code,
						reason: message.toString(),
						wasClean: this._closeFrameReceived && this._closeFrameSent
					});
					event[kTarget] = this;
					callListener(handler, this, event);
				};
				else if (type === "error") wrapper = function onError(error) {
					const event = new ErrorEvent("error", {
						error,
						message: error.message
					});
					event[kTarget] = this;
					callListener(handler, this, event);
				};
				else if (type === "open") wrapper = function onOpen() {
					const event = new Event("open");
					event[kTarget] = this;
					callListener(handler, this, event);
				};
				else return;
				wrapper[kForOnEventAttribute] = !!options[kForOnEventAttribute];
				wrapper[kListener] = handler;
				if (options.once) this.once(type, wrapper);
				else this.on(type, wrapper);
			},
			/**
			* Remove an event listener.
			*
			* @param {String} type A string representing the event type to remove
			* @param {(Function|Object)} handler The listener to remove
			* @public
			*/
			removeEventListener(type, handler) {
				for (const listener of this.listeners(type)) if (listener[kListener] === handler && !listener[kForOnEventAttribute]) {
					this.removeListener(type, listener);
					break;
				}
			}
		},
		MessageEvent
	};
	/**
	* Call an event listener
	*
	* @param {(Function|Object)} listener The listener to call
	* @param {*} thisArg The value to use as `this`` when calling the listener
	* @param {Event} event The event to pass to the listener
	* @private
	*/
	function callListener(listener, thisArg, event) {
		if (typeof listener === "object" && listener.handleEvent) listener.handleEvent.call(listener, event);
		else listener.call(thisArg, event);
	}
}));
// node_modules/ws/lib/extension.js
var require_extension = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var { tokenChars } = require_validation();
	/**
	* Adds an offer to the map of extension offers or a parameter to the map of
	* parameters.
	*
	* @param {Object} dest The map of extension offers or parameters
	* @param {String} name The extension or parameter name
	* @param {(Object|Boolean|String)} elem The extension parameters or the
	*     parameter value
	* @private
	*/
	function push(dest, name, elem) {
		if (dest[name] === void 0) dest[name] = [elem];
		else dest[name].push(elem);
	}
	/**
	* Parses the `Sec-WebSocket-Extensions` header into an object.
	*
	* @param {String} header The field value of the header
	* @return {Object} The parsed object
	* @public
	*/
	function parse(header) {
		const offers = Object.create(null);
		let params = Object.create(null);
		let mustUnescape = false;
		let isEscaping = false;
		let inQuotes = false;
		let extensionName;
		let paramName;
		let start = -1;
		let code = -1;
		let end = -1;
		let i = 0;
		for (; i < header.length; i++) {
			code = header.charCodeAt(i);
			if (extensionName === void 0) {
				if (end === -1 && tokenChars[code] === 1) {
					if (start === -1) start = i;
				} else if (i !== 0 && (code === 32 || code === 9)) {
					if (end === -1 && start !== -1) end = i;
				} else if (code === 59 || code === 44) {
					if (start === -1) throw new SyntaxError(`Unexpected character at index ${i}`);
					if (end === -1) end = i;
					const name = header.slice(start, end);
					if (code === 44) {
						push(offers, name, params);
						params = Object.create(null);
					} else extensionName = name;
					start = end = -1;
				} else throw new SyntaxError(`Unexpected character at index ${i}`);
			} else if (paramName === void 0) {
				if (end === -1 && tokenChars[code] === 1) {
					if (start === -1) start = i;
				} else if (code === 32 || code === 9) {
					if (end === -1 && start !== -1) end = i;
				} else if (code === 59 || code === 44) {
					if (start === -1) throw new SyntaxError(`Unexpected character at index ${i}`);
					if (end === -1) end = i;
					push(params, header.slice(start, end), true);
					if (code === 44) {
						push(offers, extensionName, params);
						params = Object.create(null);
						extensionName = void 0;
					}
					start = end = -1;
				} else if (code === 61 && start !== -1 && end === -1) {
					paramName = header.slice(start, i);
					start = end = -1;
				} else throw new SyntaxError(`Unexpected character at index ${i}`);
			} else if (isEscaping) {
				if (tokenChars[code] !== 1) throw new SyntaxError(`Unexpected character at index ${i}`);
				if (start === -1) start = i;
				else if (!mustUnescape) mustUnescape = true;
				isEscaping = false;
			} else if (inQuotes) {
				if (tokenChars[code] === 1) {
					if (start === -1) start = i;
				} else if (code === 34 && start !== -1) {
					inQuotes = false;
					end = i;
				} else if (code === 92) isEscaping = true;
				else throw new SyntaxError(`Unexpected character at index ${i}`);
			} else if (code === 34 && header.charCodeAt(i - 1) === 61) inQuotes = true;
			else if (end === -1 && tokenChars[code] === 1) {
				if (start === -1) start = i;
			} else if (start !== -1 && (code === 32 || code === 9)) {
				if (end === -1) end = i;
			} else if (code === 59 || code === 44) {
				if (start === -1) throw new SyntaxError(`Unexpected character at index ${i}`);
				if (end === -1) end = i;
				let value = header.slice(start, end);
				if (mustUnescape) {
					value = value.replace(/\\/g, "");
					mustUnescape = false;
				}
				push(params, paramName, value);
				if (code === 44) {
					push(offers, extensionName, params);
					params = Object.create(null);
					extensionName = void 0;
				}
				paramName = void 0;
				start = end = -1;
			} else throw new SyntaxError(`Unexpected character at index ${i}`);
		}
		if (start === -1 || inQuotes || code === 32 || code === 9) throw new SyntaxError("Unexpected end of input");
		if (end === -1) end = i;
		const token = header.slice(start, end);
		if (extensionName === void 0) push(offers, token, params);
		else {
			if (paramName === void 0) push(params, token, true);
			else if (mustUnescape) push(params, paramName, token.replace(/\\/g, ""));
			else push(params, paramName, token);
			push(offers, extensionName, params);
		}
		return offers;
	}
	/**
	* Builds the `Sec-WebSocket-Extensions` header field value.
	*
	* @param {Object} extensions The map of extensions and parameters to format
	* @return {String} A string representing the given object
	* @public
	*/
	function format(extensions) {
		return Object.keys(extensions).map((extension) => {
			let configurations = extensions[extension];
			if (!Array.isArray(configurations)) configurations = [configurations];
			return configurations.map((params) => {
				return [extension].concat(Object.keys(params).map((k) => {
					let values = params[k];
					if (!Array.isArray(values)) values = [values];
					return values.map((v) => v === true ? k : `${k}=${v}`).join("; ");
				})).join("; ");
			}).join(", ");
		}).join(", ");
	}
	module.exports = {
		format,
		parse
	};
}));
// node_modules/ws/lib/websocket.js
var require_websocket = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var EventEmitter = __require("events");
	var https = __require("https");
	var http = __require("http");
	var net = __require("net");
	var querystring = __require("querystring");
	var tls = __require("tls");
	var { randomBytes, createHash } = __require("crypto");
	var { Duplex, Readable } = __require("stream");
	var { URL } = __require("url");
	var PerMessageDeflate = require_permessage_deflate();
	var Receiver = require_receiver();
	var Sender = require_sender();
	var { isBlob } = require_validation();
	var { BINARY_TYPES, CLOSE_TIMEOUT, EMPTY_BUFFER, GUID, kForOnEventAttribute, kListener, kStatusCode, kWebSocket, NOOP } = require_constants();
	var { EventTarget: { addEventListener, removeEventListener } } = require_event_target();
	var { format, parse } = require_extension();
	var { toBuffer } = require_buffer_util();
	var kAborted = Symbol("kAborted");
	var protocolVersions = [8, 13];
	var readyStates = [
		"CONNECTING",
		"OPEN",
		"CLOSING",
		"CLOSED"
	];
	var subprotocolRegex = /^[!#$%&'*+\-.0-9A-Z^_`|a-z~]+$/;
	/**
	* Class representing a WebSocket.
	*
	* @extends EventEmitter
	*/
	var WebSocket = class WebSocket extends EventEmitter {
		/**
		* Create a new `WebSocket`.
		*
		* @param {(String|URL)} address The URL to which to connect
		* @param {(String|String[])} [protocols] The subprotocols
		* @param {Object} [options] Connection options
		*/
		constructor(address, protocols, options) {
			super();
			this._binaryType = BINARY_TYPES[0];
			this._closeCode = 1006;
			this._closeFrameReceived = false;
			this._closeFrameSent = false;
			this._closeMessage = EMPTY_BUFFER;
			this._closeTimer = null;
			this._errorEmitted = false;
			this._extensions = {};
			this._paused = false;
			this._protocol = "";
			this._readyState = WebSocket.CONNECTING;
			this._receiver = null;
			this._sender = null;
			this._socket = null;
			if (address !== null) {
				this._bufferedAmount = 0;
				this._isServer = false;
				this._redirects = 0;
				if (protocols === void 0) {
					if (!options || options.protocols === void 0) protocols = [];
					else if (Array.isArray(options.protocols)) protocols = options.protocols;
					else protocols = [options.protocols];
				} else if (!Array.isArray(protocols)) {
					if (typeof protocols === "object" && protocols !== null) {
						options = protocols;
						if (options.protocols === void 0) protocols = [];
						else if (Array.isArray(options.protocols)) protocols = options.protocols;
						else protocols = [options.protocols];
					} else protocols = [protocols];
				}
				options = initAsClient(this, address, protocols, options);
			} else this._isServer = true;
			if (options.autoPong) {
				this._autoPong = true;
				this._autoPongComplete = () => autoPongComplete(this);
				this._pendingAutoPongs = 0;
				this._maxPendingAutoPongs = options.maxPendingAutoPongs | 0;
			}
			this._closeTimeout = options.closeTimeout;
		}
		/**
		* For historical reasons, the custom "nodebuffer" type is used by the default
		* instead of "blob".
		*
		* @type {String}
		*/
		get binaryType() {
			return this._binaryType;
		}
		set binaryType(type) {
			if (!BINARY_TYPES.includes(type)) return;
			this._binaryType = type;
			if (this._receiver) this._receiver._binaryType = type;
		}
		/**
		* @type {Number}
		*/
		get bufferedAmount() {
			if (!this._socket) return this._bufferedAmount;
			return this._socket._writableState.length + this._sender._bufferedBytes;
		}
		/**
		* @type {String}
		*/
		get extensions() {
			return Object.keys(this._extensions).join();
		}
		/**
		* @type {Boolean}
		*/
		get isPaused() {
			return this._paused;
		}
		/**
		* @type {Function}
		*/
		/* istanbul ignore next */
		get onclose() {
			return null;
		}
		/**
		* @type {Function}
		*/
		/* istanbul ignore next */
		get onerror() {
			return null;
		}
		/**
		* @type {Function}
		*/
		/* istanbul ignore next */
		get onopen() {
			return null;
		}
		/**
		* @type {Function}
		*/
		/* istanbul ignore next */
		get onmessage() {
			return null;
		}
		/**
		* @type {String}
		*/
		get protocol() {
			return this._protocol;
		}
		/**
		* @type {Number}
		*/
		get readyState() {
			return this._readyState;
		}
		/**
		* @type {String}
		*/
		get url() {
			return this._url;
		}
		/**
		* Set up the socket and the internal resources.
		*
		* @param {Duplex} socket The network socket between the server and client
		* @param {Buffer} head The first packet of the upgraded stream
		* @param {Object} options Options object
		* @param {Boolean} [options.allowSynchronousEvents=false] Specifies whether
		*     any of the `'message'`, `'ping'`, and `'pong'` events can be emitted
		*     multiple times in the same tick
		* @param {Function} [options.generateMask] The function used to generate the
		*     masking key
		* @param {Number} [options.maxBufferedChunks=0] The maximum number of
		*     buffered data chunks
		* @param {Number} [options.maxFragments=0] The maximum number of message
		*     fragments
		* @param {Number} [options.maxPayload=0] The maximum allowed message size
		* @param {Boolean} [options.skipUTF8Validation=false] Specifies whether or
		*     not to skip UTF-8 validation for text and close messages
		* @private
		*/
		setSocket(socket, head, options) {
			const receiver = new Receiver({
				allowSynchronousEvents: options.allowSynchronousEvents,
				binaryType: this.binaryType,
				extensions: this._extensions,
				isServer: this._isServer,
				maxBufferedChunks: options.maxBufferedChunks,
				maxFragments: options.maxFragments,
				maxPayload: options.maxPayload,
				skipUTF8Validation: options.skipUTF8Validation
			});
			const sender = new Sender(socket, this._extensions, options.generateMask);
			this._receiver = receiver;
			this._sender = sender;
			this._socket = socket;
			receiver[kWebSocket] = this;
			sender[kWebSocket] = this;
			socket[kWebSocket] = this;
			receiver.on("conclude", receiverOnConclude);
			receiver.on("drain", receiverOnDrain);
			receiver.on("error", receiverOnError);
			receiver.on("message", receiverOnMessage);
			receiver.on("ping", receiverOnPing);
			receiver.on("pong", receiverOnPong);
			sender.onerror = senderOnError;
			if (socket.setTimeout) socket.setTimeout(0);
			if (socket.setNoDelay) socket.setNoDelay();
			if (head.length > 0) socket.unshift(head);
			socket.on("close", socketOnClose);
			socket.on("data", socketOnData);
			socket.on("end", socketOnEnd);
			socket.on("error", socketOnError);
			this._readyState = WebSocket.OPEN;
			this.emit("open");
		}
		/**
		* Emit the `'close'` event.
		*
		* @private
		*/
		emitClose() {
			if (!this._socket) {
				this._readyState = WebSocket.CLOSED;
				this.emit("close", this._closeCode, this._closeMessage);
				return;
			}
			if (this._extensions[PerMessageDeflate.extensionName]) this._extensions[PerMessageDeflate.extensionName].cleanup();
			this._receiver.removeAllListeners();
			this._readyState = WebSocket.CLOSED;
			this.emit("close", this._closeCode, this._closeMessage);
		}
		/**
		* Start a closing handshake.
		*
		*          +----------+   +-----------+   +----------+
		*     - - -|ws.close()|-->|close frame|-->|ws.close()|- - -
		*    |     +----------+   +-----------+   +----------+     |
		*          +----------+   +-----------+         |
		* CLOSING  |ws.close()|<--|close frame|<--+-----+       CLOSING
		*          +----------+   +-----------+   |
		*    |           |                        |   +---+        |
		*                +------------------------+-->|fin| - - - -
		*    |         +---+                      |   +---+
		*     - - - - -|fin|<---------------------+
		*              +---+
		*
		* @param {Number} [code] Status code explaining why the connection is closing
		* @param {(String|Buffer)} [data] The reason why the connection is
		*     closing
		* @public
		*/
		close(code, data) {
			if (this.readyState === WebSocket.CLOSED) return;
			if (this.readyState === WebSocket.CONNECTING) {
				abortHandshake(this, this._req, "WebSocket was closed before the connection was established");
				return;
			}
			if (this.readyState === WebSocket.CLOSING) {
				if (this._closeFrameSent && (this._closeFrameReceived || this._receiver._writableState.errorEmitted)) this._socket.end();
				return;
			}
			this._sender.close(code, data, !this._isServer, (err) => {
				if (err) return;
				this._closeFrameSent = true;
				if (this._closeFrameReceived || this._receiver._writableState.errorEmitted) this._socket.end();
			});
			this._readyState = WebSocket.CLOSING;
			setCloseTimer(this);
		}
		/**
		* Pause the socket.
		*
		* @public
		*/
		pause() {
			if (this.readyState === WebSocket.CONNECTING || this.readyState === WebSocket.CLOSED) return;
			this._paused = true;
			this._socket.pause();
		}
		/**
		* Send a ping.
		*
		* @param {*} [data] The data to send
		* @param {Boolean} [mask] Indicates whether or not to mask `data`
		* @param {Function} [cb] Callback which is executed when the ping is sent
		* @public
		*/
		ping(data, mask, cb) {
			if (this.readyState === WebSocket.CONNECTING) throw new Error("WebSocket is not open: readyState 0 (CONNECTING)");
			if (typeof data === "function") {
				cb = data;
				data = mask = void 0;
			} else if (typeof mask === "function") {
				cb = mask;
				mask = void 0;
			}
			if (typeof data === "number") data = data.toString();
			if (this.readyState !== WebSocket.OPEN) {
				sendAfterClose(this, data, cb);
				return;
			}
			if (mask === void 0) mask = !this._isServer;
			this._sender.ping(data || EMPTY_BUFFER, mask, cb);
		}
		/**
		* Send a pong.
		*
		* @param {*} [data] The data to send
		* @param {Boolean} [mask] Indicates whether or not to mask `data`
		* @param {Function} [cb] Callback which is executed when the pong is sent
		* @public
		*/
		pong(data, mask, cb) {
			if (this.readyState === WebSocket.CONNECTING) throw new Error("WebSocket is not open: readyState 0 (CONNECTING)");
			if (typeof data === "function") {
				cb = data;
				data = mask = void 0;
			} else if (typeof mask === "function") {
				cb = mask;
				mask = void 0;
			}
			if (typeof data === "number") data = data.toString();
			if (this.readyState !== WebSocket.OPEN) {
				sendAfterClose(this, data, cb);
				return;
			}
			if (mask === void 0) mask = !this._isServer;
			this._sender.pong(data || EMPTY_BUFFER, mask, cb);
		}
		/**
		* Resume the socket.
		*
		* @public
		*/
		resume() {
			if (this.readyState === WebSocket.CONNECTING || this.readyState === WebSocket.CLOSED) return;
			this._paused = false;
			if (!this._receiver._writableState.needDrain) this._socket.resume();
		}
		/**
		* Send a data message.
		*
		* @param {*} data The message to send
		* @param {Object} [options] Options object
		* @param {Boolean} [options.binary] Specifies whether `data` is binary or
		*     text
		* @param {Boolean} [options.compress] Specifies whether or not to compress
		*     `data`
		* @param {Boolean} [options.fin=true] Specifies whether the fragment is the
		*     last one
		* @param {Boolean} [options.mask] Specifies whether or not to mask `data`
		* @param {Function} [cb] Callback which is executed when data is written out
		* @public
		*/
		send(data, options, cb) {
			if (this.readyState === WebSocket.CONNECTING) throw new Error("WebSocket is not open: readyState 0 (CONNECTING)");
			if (typeof options === "function") {
				cb = options;
				options = {};
			}
			if (typeof data === "number") data = data.toString();
			if (this.readyState !== WebSocket.OPEN) {
				sendAfterClose(this, data, cb);
				return;
			}
			const opts = {
				binary: typeof data !== "string",
				mask: !this._isServer,
				compress: true,
				fin: true,
				...options
			};
			if (!this._extensions[PerMessageDeflate.extensionName]) opts.compress = false;
			this._sender.send(data || EMPTY_BUFFER, opts, cb);
		}
		/**
		* Forcibly close the connection.
		*
		* @public
		*/
		terminate() {
			if (this.readyState === WebSocket.CLOSED) return;
			if (this.readyState === WebSocket.CONNECTING) {
				abortHandshake(this, this._req, "WebSocket was closed before the connection was established");
				return;
			}
			if (this._socket) {
				this._readyState = WebSocket.CLOSING;
				this._socket.destroy();
			}
		}
	};
	/**
	* @constant {Number} CONNECTING
	* @memberof WebSocket
	*/
	Object.defineProperty(WebSocket, "CONNECTING", {
		enumerable: true,
		value: readyStates.indexOf("CONNECTING")
	});
	/**
	* @constant {Number} CONNECTING
	* @memberof WebSocket.prototype
	*/
	Object.defineProperty(WebSocket.prototype, "CONNECTING", {
		enumerable: true,
		value: readyStates.indexOf("CONNECTING")
	});
	/**
	* @constant {Number} OPEN
	* @memberof WebSocket
	*/
	Object.defineProperty(WebSocket, "OPEN", {
		enumerable: true,
		value: readyStates.indexOf("OPEN")
	});
	/**
	* @constant {Number} OPEN
	* @memberof WebSocket.prototype
	*/
	Object.defineProperty(WebSocket.prototype, "OPEN", {
		enumerable: true,
		value: readyStates.indexOf("OPEN")
	});
	/**
	* @constant {Number} CLOSING
	* @memberof WebSocket
	*/
	Object.defineProperty(WebSocket, "CLOSING", {
		enumerable: true,
		value: readyStates.indexOf("CLOSING")
	});
	/**
	* @constant {Number} CLOSING
	* @memberof WebSocket.prototype
	*/
	Object.defineProperty(WebSocket.prototype, "CLOSING", {
		enumerable: true,
		value: readyStates.indexOf("CLOSING")
	});
	/**
	* @constant {Number} CLOSED
	* @memberof WebSocket
	*/
	Object.defineProperty(WebSocket, "CLOSED", {
		enumerable: true,
		value: readyStates.indexOf("CLOSED")
	});
	/**
	* @constant {Number} CLOSED
	* @memberof WebSocket.prototype
	*/
	Object.defineProperty(WebSocket.prototype, "CLOSED", {
		enumerable: true,
		value: readyStates.indexOf("CLOSED")
	});
	[
		"binaryType",
		"bufferedAmount",
		"extensions",
		"isPaused",
		"protocol",
		"readyState",
		"url"
	].forEach((property) => {
		Object.defineProperty(WebSocket.prototype, property, { enumerable: true });
	});
	[
		"open",
		"error",
		"close",
		"message"
	].forEach((method) => {
		Object.defineProperty(WebSocket.prototype, `on${method}`, {
			enumerable: true,
			get() {
				for (const listener of this.listeners(method)) if (listener[kForOnEventAttribute]) return listener[kListener];
				return null;
			},
			set(handler) {
				for (const listener of this.listeners(method)) if (listener[kForOnEventAttribute]) {
					this.removeListener(method, listener);
					break;
				}
				if (typeof handler !== "function") return;
				this.addEventListener(method, handler, { [kForOnEventAttribute]: true });
			}
		});
	});
	WebSocket.prototype.addEventListener = addEventListener;
	WebSocket.prototype.removeEventListener = removeEventListener;
	module.exports = WebSocket;
	/**
	* Initialize a WebSocket client.
	*
	* @param {WebSocket} websocket The client to initialize
	* @param {(String|URL)} address The URL to which to connect
	* @param {Array} protocols The subprotocols
	* @param {Object} [options] Connection options
	* @param {Boolean} [options.allowSynchronousEvents=true] Specifies whether any
	*     of the `'message'`, `'ping'`, and `'pong'` events can be emitted multiple
	*     times in the same tick
	* @param {Boolean} [options.autoPong=true] Specifies whether or not to
	*     automatically send a pong in response to a ping
	* @param {Number} [options.closeTimeout=30000] Duration in milliseconds to wait
	*     for the closing handshake to finish after `websocket.close()` is called
	* @param {Function} [options.finishRequest] A function which can be used to
	*     customize the headers of each http request before it is sent
	* @param {Boolean} [options.followRedirects=false] Whether or not to follow
	*     redirects
	* @param {Function} [options.generateMask] The function used to generate the
	*     masking key
	* @param {Number} [options.handshakeTimeout] Timeout in milliseconds for the
	*     handshake request
	* @param {Number} [options.maxBufferedChunks=262144] The maximum number of
	*     buffered data chunks
	* @param {Number} [options.maxFragments=16384] The maximum number of message
	*     fragments
	* @param {Number} [options.maxPayload=104857600] The maximum allowed message
	*     size
	* @param {Number} [options.maxPendingAutoPongs=60] The maximum number of
	*     pending automatic pongs
	* @param {Number} [options.maxRedirects=10] The maximum number of redirects
	*     allowed
	* @param {String} [options.origin] Value of the `Origin` or
	*     `Sec-WebSocket-Origin` header
	* @param {(Boolean|Object)} [options.perMessageDeflate=true] Enable/disable
	*     permessage-deflate
	* @param {Number} [options.protocolVersion=13] Value of the
	*     `Sec-WebSocket-Version` header
	* @param {Boolean} [options.skipUTF8Validation=false] Specifies whether or
	*     not to skip UTF-8 validation for text and close messages
	* @return {Object} The resolved options object used for initialization
	* @private
	*/
	function initAsClient(websocket, address, protocols, options) {
		const opts = {
			allowSynchronousEvents: true,
			autoPong: true,
			closeTimeout: CLOSE_TIMEOUT,
			protocolVersion: protocolVersions[1],
			maxBufferedChunks: 262144,
			maxFragments: 16384,
			maxPayload: 0x6400000,
			maxPendingAutoPongs: 60,
			skipUTF8Validation: false,
			perMessageDeflate: true,
			followRedirects: false,
			maxRedirects: 10,
			...options,
			socketPath: void 0,
			hostname: void 0,
			protocol: void 0,
			protocols: void 0,
			timeout: void 0,
			method: "GET",
			host: void 0,
			path: void 0,
			port: void 0
		};
		if (!protocolVersions.includes(opts.protocolVersion)) throw new RangeError(`Unsupported protocol version: ${opts.protocolVersion} (supported versions: ${protocolVersions.join(", ")})`);
		let parsedUrl;
		if (address instanceof URL) parsedUrl = address;
		else try {
			parsedUrl = new URL(address);
		} catch {
			throw new SyntaxError(`Invalid URL: ${address}`);
		}
		if (parsedUrl.protocol === "http:" || parsedUrl.protocol === "https:") {
			parsedUrl = new URL(parsedUrl);
			parsedUrl.protocol = parsedUrl.protocol === "http:" ? "ws:" : "wss:";
		}
		websocket._url = parsedUrl.href;
		const isSecure = parsedUrl.protocol === "wss:";
		const isIpcUrl = parsedUrl.protocol === "ws+unix:";
		let invalidUrlMessage;
		if (parsedUrl.protocol !== "ws:" && !isSecure && !isIpcUrl) invalidUrlMessage = "The URL's protocol must be one of \"ws:\", \"wss:\", \"http:\", \"https:\", or \"ws+unix:\"";
		else if (isIpcUrl && !parsedUrl.pathname) invalidUrlMessage = "The URL's pathname is empty";
		else if (parsedUrl.hash) invalidUrlMessage = "The URL contains a fragment identifier";
		if (invalidUrlMessage) {
			const err = new SyntaxError(invalidUrlMessage);
			if (websocket._redirects === 0) throw err;
			else {
				emitErrorAndClose(websocket, err);
				return;
			}
		}
		const defaultPort = isSecure ? 443 : 80;
		const key = randomBytes(16).toString("base64");
		const request = isSecure ? https.request : http.request;
		const protocolSet = /* @__PURE__ */ new Set();
		let perMessageDeflate;
		opts.createConnection = opts.createConnection || (isSecure ? tlsConnect : netConnect);
		opts.defaultPort = opts.defaultPort || defaultPort;
		opts.port = parsedUrl.port || defaultPort;
		opts.host = parsedUrl.hostname.startsWith("[") ? parsedUrl.hostname.slice(1, -1) : parsedUrl.hostname;
		opts.headers = {
			...opts.headers,
			"Sec-WebSocket-Version": opts.protocolVersion,
			"Sec-WebSocket-Key": key,
			Connection: "Upgrade",
			Upgrade: "websocket"
		};
		opts.path = parsedUrl.pathname + parsedUrl.search;
		opts.timeout = opts.handshakeTimeout;
		if (opts.perMessageDeflate) {
			perMessageDeflate = new PerMessageDeflate({
				...opts.perMessageDeflate,
				isServer: false,
				maxPayload: opts.maxPayload
			});
			opts.headers["Sec-WebSocket-Extensions"] = format({ [PerMessageDeflate.extensionName]: perMessageDeflate.offer() });
		}
		if (protocols.length) {
			for (const protocol of protocols) {
				if (typeof protocol !== "string" || !subprotocolRegex.test(protocol) || protocolSet.has(protocol)) throw new SyntaxError("An invalid or duplicated subprotocol was specified");
				protocolSet.add(protocol);
			}
			opts.headers["Sec-WebSocket-Protocol"] = protocols.join(",");
		}
		if (opts.origin) {
			if (opts.protocolVersion < 13) opts.headers["Sec-WebSocket-Origin"] = opts.origin;
			else opts.headers.Origin = opts.origin;
		}
		if (parsedUrl.username || parsedUrl.password) opts.auth = `${querystring.unescape(parsedUrl.username)}:${querystring.unescape(parsedUrl.password)}`;
		if (isIpcUrl) {
			const i = opts.path.indexOf(":");
			if (i === -1) {
				opts.socketPath = opts.path;
				opts.path = "";
			} else {
				opts.socketPath = opts.path.slice(0, i);
				opts.path = opts.path.slice(i + 1);
			}
		}
		let req;
		if (opts.followRedirects) {
			if (websocket._redirects === 0) {
				websocket._originalIpc = isIpcUrl;
				websocket._originalSecure = isSecure;
				websocket._originalHostOrSocketPath = isIpcUrl ? opts.socketPath : parsedUrl.host;
				const headers = options && options.headers;
				options = {
					...options,
					headers: {}
				};
				if (headers) for (const [key, value] of Object.entries(headers)) options.headers[key.toLowerCase()] = value;
			} else if (websocket.listenerCount("redirect") === 0) {
				const isSameHost = isIpcUrl ? websocket._originalIpc ? opts.socketPath === websocket._originalHostOrSocketPath : false : websocket._originalIpc ? false : parsedUrl.host === websocket._originalHostOrSocketPath;
				if (!isSameHost || websocket._originalSecure && !isSecure) {
					delete opts.headers.authorization;
					delete opts.headers.cookie;
					if (!isSameHost) delete opts.headers.host;
					opts.auth = void 0;
				}
			}
			if (opts.auth && !options.headers.authorization) options.headers.authorization = "Basic " + Buffer.from(opts.auth).toString("base64");
			try {
				req = websocket._req = request(opts);
			} catch (err) {
				if (websocket._redirects === 0) throw err;
				emitErrorAndClose(websocket, err);
				return;
			}
			if (websocket._redirects) websocket.emit("redirect", websocket.url, req);
		} else req = websocket._req = request(opts);
		if (opts.timeout) req.on("timeout", () => {
			abortHandshake(websocket, req, "Opening handshake has timed out");
		});
		req.on("error", (err) => {
			if (req === null || req[kAborted]) return;
			req = websocket._req = null;
			emitErrorAndClose(websocket, err);
		});
		req.on("information", (info) => {
			if (req[kAborted]) return;
			abortHandshake(websocket, req, `Unexpected server response: ${info.statusCode}`);
		});
		req.on("response", (res) => {
			if (req[kAborted]) return;
			const location = res.headers.location;
			const statusCode = res.statusCode;
			if (location && opts.followRedirects && statusCode >= 300 && statusCode < 400) {
				if (++websocket._redirects > opts.maxRedirects) {
					abortHandshake(websocket, req, "Maximum redirects exceeded");
					return;
				}
				req.abort();
				let addr;
				try {
					addr = new URL(location, address);
				} catch (e) {
					emitErrorAndClose(websocket, /* @__PURE__ */ new SyntaxError(`Invalid URL: ${location}`));
					return;
				}
				initAsClient(websocket, addr, protocols, options);
			} else if (!websocket.emit("unexpected-response", req, res)) abortHandshake(websocket, req, `Unexpected server response: ${res.statusCode}`);
		});
		req.on("upgrade", (res, socket, head) => {
			if (req[kAborted]) return;
			websocket.emit("upgrade", res);
			if (websocket.readyState !== WebSocket.CONNECTING) return;
			req = websocket._req = null;
			const upgrade = res.headers.upgrade;
			if (upgrade === void 0 || upgrade.toLowerCase() !== "websocket") {
				abortHandshake(websocket, socket, "Invalid Upgrade header");
				return;
			}
			const digest = createHash("sha1").update(key + GUID).digest("base64");
			if (res.headers["sec-websocket-accept"] !== digest) {
				abortHandshake(websocket, socket, "Invalid Sec-WebSocket-Accept header");
				return;
			}
			const serverProt = res.headers["sec-websocket-protocol"];
			let protError;
			if (serverProt !== void 0) {
				if (!protocolSet.size) protError = "Server sent a subprotocol but none was requested";
				else if (!protocolSet.has(serverProt)) protError = "Server sent an invalid subprotocol";
			} else if (protocolSet.size) protError = "Server sent no subprotocol";
			if (protError) {
				abortHandshake(websocket, socket, protError);
				return;
			}
			if (serverProt) websocket._protocol = serverProt;
			const secWebSocketExtensions = res.headers["sec-websocket-extensions"];
			if (secWebSocketExtensions !== void 0) {
				if (!perMessageDeflate) {
					abortHandshake(websocket, socket, "Server sent a Sec-WebSocket-Extensions header but no extension was requested");
					return;
				}
				let extensions;
				try {
					extensions = parse(secWebSocketExtensions);
				} catch (err) {
					abortHandshake(websocket, socket, "Invalid Sec-WebSocket-Extensions header");
					return;
				}
				const extensionNames = Object.keys(extensions);
				if (extensionNames.length !== 1 || extensionNames[0] !== PerMessageDeflate.extensionName) {
					abortHandshake(websocket, socket, "Server indicated an extension that was not requested");
					return;
				}
				try {
					perMessageDeflate.accept(extensions[PerMessageDeflate.extensionName]);
				} catch (err) {
					abortHandshake(websocket, socket, "Invalid Sec-WebSocket-Extensions header");
					return;
				}
				websocket._extensions[PerMessageDeflate.extensionName] = perMessageDeflate;
			}
			websocket.setSocket(socket, head, {
				allowSynchronousEvents: opts.allowSynchronousEvents,
				generateMask: opts.generateMask,
				maxBufferedChunks: opts.maxBufferedChunks,
				maxFragments: opts.maxFragments,
				maxPayload: opts.maxPayload,
				skipUTF8Validation: opts.skipUTF8Validation
			});
		});
		if (opts.finishRequest) opts.finishRequest(req, websocket);
		else req.end();
		return opts;
	}
	/**
	* Emit the `'error'` and `'close'` events.
	*
	* @param {WebSocket} websocket The WebSocket instance
	* @param {Error} err The error to emit
	* @private
	*/
	function emitErrorAndClose(websocket, err) {
		websocket._readyState = WebSocket.CLOSING;
		websocket._errorEmitted = true;
		websocket.emit("error", err);
		websocket.emitClose();
	}
	/**
	* Create a `net.Socket` and initiate a connection.
	*
	* @param {Object} options Connection options
	* @return {net.Socket} The newly created socket used to start the connection
	* @private
	*/
	function netConnect(options) {
		options.path = options.socketPath;
		return net.connect(options);
	}
	/**
	* Create a `tls.TLSSocket` and initiate a connection.
	*
	* @param {Object} options Connection options
	* @return {tls.TLSSocket} The newly created socket used to start the connection
	* @private
	*/
	function tlsConnect(options) {
		options.path = void 0;
		if (!options.servername && options.servername !== "") options.servername = net.isIP(options.host) ? "" : options.host;
		return tls.connect(options);
	}
	/**
	* Abort the handshake and emit an error.
	*
	* @param {WebSocket} websocket The WebSocket instance
	* @param {(http.ClientRequest|net.Socket|tls.Socket)} stream The request to
	*     abort or the socket to destroy
	* @param {String} message The error message
	* @private
	*/
	function abortHandshake(websocket, stream, message) {
		websocket._readyState = WebSocket.CLOSING;
		const err = new Error(message);
		Error.captureStackTrace(err, abortHandshake);
		if (stream.setHeader) {
			stream[kAborted] = true;
			stream.abort();
			if (stream.socket && !stream.socket.destroyed) stream.socket.destroy();
			process.nextTick(emitErrorAndClose, websocket, err);
		} else {
			stream.destroy(err);
			stream.once("error", websocket.emit.bind(websocket, "error"));
			stream.once("close", websocket.emitClose.bind(websocket));
		}
	}
	/**
	* Handle cases where the `ping()`, `pong()`, or `send()` methods are called
	* when the `readyState` attribute is `CLOSING` or `CLOSED`.
	*
	* @param {WebSocket} websocket The WebSocket instance
	* @param {*} [data] The data to send
	* @param {Function} [cb] Callback
	* @private
	*/
	function sendAfterClose(websocket, data, cb) {
		if (data) {
			const length = isBlob(data) ? data.size : toBuffer(data).length;
			if (websocket._socket) websocket._sender._bufferedBytes += length;
			else websocket._bufferedAmount += length;
		}
		if (cb) {
			const err = /* @__PURE__ */ new Error(`WebSocket is not open: readyState ${websocket.readyState} (${readyStates[websocket.readyState]})`);
			process.nextTick(cb, err);
		}
	}
	/**
	* The listener of the `Receiver` `'conclude'` event.
	*
	* @param {Number} code The status code
	* @param {Buffer} reason The reason for closing
	* @private
	*/
	function receiverOnConclude(code, reason) {
		const websocket = this[kWebSocket];
		websocket._closeFrameReceived = true;
		websocket._closeCode = code;
		if (reason.length === 0) websocket._closeMessage = EMPTY_BUFFER;
		else {
			websocket._closeMessage = Buffer.allocUnsafeSlow(reason.length);
			websocket._closeMessage.set(reason);
		}
		if (websocket._socket[kWebSocket] === void 0) return;
		websocket._socket.removeListener("data", socketOnData);
		process.nextTick(resume, websocket._socket);
		if (code === 1005) websocket.close();
		else websocket.close(code, reason);
	}
	/**
	* The listener of the `Receiver` `'drain'` event.
	*
	* @private
	*/
	function receiverOnDrain() {
		const websocket = this[kWebSocket];
		if (!websocket.isPaused) websocket._socket.resume();
	}
	/**
	* The listener of the `Receiver` `'error'` event.
	*
	* @param {(RangeError|Error)} err The emitted error
	* @private
	*/
	function receiverOnError(err) {
		const websocket = this[kWebSocket];
		if (websocket._socket[kWebSocket] !== void 0) {
			websocket._socket.removeListener("data", socketOnData);
			process.nextTick(resume, websocket._socket);
			websocket.close(err[kStatusCode]);
		}
		if (!websocket._errorEmitted) {
			websocket._errorEmitted = true;
			websocket.emit("error", err);
		}
	}
	/**
	* The listener of the `Receiver` `'finish'` event.
	*
	* @private
	*/
	function receiverOnFinish() {
		this[kWebSocket].emitClose();
	}
	/**
	* The listener of the `Receiver` `'message'` event.
	*
	* @param {Buffer|ArrayBuffer|Buffer[])} data The message
	* @param {Boolean} isBinary Specifies whether the message is binary or not
	* @private
	*/
	function receiverOnMessage(data, isBinary) {
		this[kWebSocket].emit("message", data, isBinary);
	}
	/**
	* The listener of the `Receiver` `'ping'` event.
	*
	* @param {Buffer} data The data included in the ping frame
	* @private
	*/
	function receiverOnPing(data) {
		const websocket = this[kWebSocket];
		if (websocket._autoPong && websocket.readyState === WebSocket.OPEN) {
			if (websocket._maxPendingAutoPongs > 0 && websocket._pendingAutoPongs >= websocket._maxPendingAutoPongs) websocket.terminate();
			else {
				websocket._pendingAutoPongs++;
				websocket.pong(data, !this._isServer, websocket._autoPongComplete);
			}
		}
		websocket.emit("ping", data);
	}
	/**
	* The callback for automatic pong responses.
	*
	* @param {WebSocket} websocket The WebSocket instance
	* @private
	*/
	function autoPongComplete(websocket) {
		websocket._pendingAutoPongs--;
	}
	/**
	* The listener of the `Receiver` `'pong'` event.
	*
	* @param {Buffer} data The data included in the pong frame
	* @private
	*/
	function receiverOnPong(data) {
		this[kWebSocket].emit("pong", data);
	}
	/**
	* Resume a readable stream
	*
	* @param {Readable} stream The readable stream
	* @private
	*/
	function resume(stream) {
		stream.resume();
	}
	/**
	* The `Sender` error event handler.
	*
	* @param {Error} err The error
	* @private
	*/
	function senderOnError(err) {
		const websocket = this[kWebSocket];
		if (websocket.readyState === WebSocket.CLOSED) return;
		if (websocket.readyState === WebSocket.OPEN) {
			websocket._readyState = WebSocket.CLOSING;
			setCloseTimer(websocket);
		}
		this._socket.end();
		if (!websocket._errorEmitted) {
			websocket._errorEmitted = true;
			websocket.emit("error", err);
		}
	}
	/**
	* Set a timer to destroy the underlying raw socket of a WebSocket.
	*
	* @param {WebSocket} websocket The WebSocket instance
	* @private
	*/
	function setCloseTimer(websocket) {
		websocket._closeTimer = setTimeout(websocket._socket.destroy.bind(websocket._socket), websocket._closeTimeout);
	}
	/**
	* The listener of the socket `'close'` event.
	*
	* @private
	*/
	function socketOnClose() {
		const websocket = this[kWebSocket];
		this.removeListener("close", socketOnClose);
		this.removeListener("data", socketOnData);
		this.removeListener("end", socketOnEnd);
		websocket._readyState = WebSocket.CLOSING;
		if (!this._readableState.endEmitted && !websocket._closeFrameReceived && !websocket._receiver._writableState.errorEmitted && this._readableState.length !== 0) {
			const chunk = this.read(this._readableState.length);
			websocket._receiver.write(chunk);
		}
		websocket._receiver.end();
		this[kWebSocket] = void 0;
		clearTimeout(websocket._closeTimer);
		if (websocket._receiver._writableState.finished || websocket._receiver._writableState.errorEmitted) websocket.emitClose();
		else {
			websocket._receiver.on("error", receiverOnFinish);
			websocket._receiver.on("finish", receiverOnFinish);
		}
	}
	/**
	* The listener of the socket `'data'` event.
	*
	* @param {Buffer} chunk A chunk of data
	* @private
	*/
	function socketOnData(chunk) {
		if (!this[kWebSocket]._receiver.write(chunk)) this.pause();
	}
	/**
	* The listener of the socket `'end'` event.
	*
	* @private
	*/
	function socketOnEnd() {
		const websocket = this[kWebSocket];
		websocket._readyState = WebSocket.CLOSING;
		websocket._receiver.end();
		this.end();
	}
	/**
	* The listener of the socket `'error'` event.
	*
	* @private
	*/
	function socketOnError() {
		const websocket = this[kWebSocket];
		this.removeListener("error", socketOnError);
		this.on("error", NOOP);
		if (websocket) {
			websocket._readyState = WebSocket.CLOSING;
			this.destroy();
		}
	}
}));
// node_modules/ws/lib/stream.js
var require_stream = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	require_websocket();
	var { Duplex } = __require("stream");
	/**
	* Emits the `'close'` event on a stream.
	*
	* @param {Duplex} stream The stream.
	* @private
	*/
	function emitClose(stream) {
		stream.emit("close");
	}
	/**
	* The listener of the `'end'` event.
	*
	* @private
	*/
	function duplexOnEnd() {
		if (!this.destroyed && this._writableState.finished) this.destroy();
	}
	/**
	* The listener of the `'error'` event.
	*
	* @param {Error} err The error
	* @private
	*/
	function duplexOnError(err) {
		this.removeListener("error", duplexOnError);
		this.destroy();
		if (this.listenerCount("error") === 0) this.emit("error", err);
	}
	/**
	* Wraps a `WebSocket` in a duplex stream.
	*
	* @param {WebSocket} ws The `WebSocket` to wrap
	* @param {Object} [options] The options for the `Duplex` constructor
	* @return {Duplex} The duplex stream
	* @public
	*/
	function createWebSocketStream(ws, options) {
		let terminateOnDestroy = true;
		const duplex = new Duplex({
			...options,
			autoDestroy: false,
			emitClose: false,
			objectMode: false,
			writableObjectMode: false
		});
		ws.on("message", function message(msg, isBinary) {
			const data = !isBinary && duplex._readableState.objectMode ? msg.toString() : msg;
			if (!duplex.push(data)) ws.pause();
		});
		ws.once("error", function error(err) {
			if (duplex.destroyed) return;
			terminateOnDestroy = false;
			duplex.destroy(err);
		});
		ws.once("close", function close() {
			if (duplex.destroyed) return;
			duplex.push(null);
		});
		duplex._destroy = function(err, callback) {
			if (ws.readyState === ws.CLOSED) {
				callback(err);
				process.nextTick(emitClose, duplex);
				return;
			}
			let called = false;
			ws.once("error", function error(err) {
				called = true;
				callback(err);
			});
			ws.once("close", function close() {
				if (!called) callback(err);
				process.nextTick(emitClose, duplex);
			});
			if (terminateOnDestroy) ws.terminate();
		};
		duplex._final = function(callback) {
			if (ws.readyState === ws.CONNECTING) {
				ws.once("open", function open() {
					duplex._final(callback);
				});
				return;
			}
			if (ws._socket === null) return;
			if (ws._socket._writableState.finished) {
				callback();
				if (duplex._readableState.endEmitted) duplex.destroy();
			} else {
				ws._socket.once("finish", function finish() {
					callback();
				});
				ws.close();
			}
		};
		duplex._read = function() {
			if (ws.isPaused) ws.resume();
		};
		duplex._write = function(chunk, encoding, callback) {
			if (ws.readyState === ws.CONNECTING) {
				ws.once("open", function open() {
					duplex._write(chunk, encoding, callback);
				});
				return;
			}
			ws.send(chunk, callback);
		};
		duplex.on("end", duplexOnEnd);
		duplex.on("error", duplexOnError);
		return duplex;
	}
	module.exports = createWebSocketStream;
}));
// node_modules/ws/lib/subprotocol.js
var require_subprotocol = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var { tokenChars } = require_validation();
	/**
	* Parses the `Sec-WebSocket-Protocol` header into a set of subprotocol names.
	*
	* @param {String} header The field value of the header
	* @return {Set} The subprotocol names
	* @public
	*/
	function parse(header) {
		const protocols = /* @__PURE__ */ new Set();
		let start = -1;
		let end = -1;
		let i = 0;
		for (; i < header.length; i++) {
			const code = header.charCodeAt(i);
			if (end === -1 && tokenChars[code] === 1) {
				if (start === -1) start = i;
			} else if (i !== 0 && (code === 32 || code === 9)) {
				if (end === -1 && start !== -1) end = i;
			} else if (code === 44) {
				if (start === -1) throw new SyntaxError(`Unexpected character at index ${i}`);
				if (end === -1) end = i;
				const protocol = header.slice(start, end);
				if (protocols.has(protocol)) throw new SyntaxError(`The "${protocol}" subprotocol is duplicated`);
				protocols.add(protocol);
				start = end = -1;
			} else throw new SyntaxError(`Unexpected character at index ${i}`);
		}
		if (start === -1 || end !== -1) throw new SyntaxError("Unexpected end of input");
		const protocol = header.slice(start, i);
		if (protocols.has(protocol)) throw new SyntaxError(`The "${protocol}" subprotocol is duplicated`);
		protocols.add(protocol);
		return protocols;
	}
	module.exports = { parse };
}));
// node_modules/ws/lib/websocket-server.js
var require_websocket_server = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var EventEmitter = __require("events");
	var http = __require("http");
	var { Duplex } = __require("stream");
	var { createHash } = __require("crypto");
	var extension = require_extension();
	var PerMessageDeflate = require_permessage_deflate();
	var subprotocol = require_subprotocol();
	var WebSocket = require_websocket();
	var { CLOSE_TIMEOUT, GUID, kWebSocket } = require_constants();
	var keyRegex = /^[+/0-9A-Za-z]{22}==$/;
	var RUNNING = 0;
	var CLOSING = 1;
	var CLOSED = 2;
	/**
	* Class representing a WebSocket server.
	*
	* @extends EventEmitter
	*/
	var WebSocketServer = class extends EventEmitter {
		/**
		* Create a `WebSocketServer` instance.
		*
		* @param {Object} options Configuration options
		* @param {Boolean} [options.allowSynchronousEvents=true] Specifies whether
		*     any of the `'message'`, `'ping'`, and `'pong'` events can be emitted
		*     multiple times in the same tick
		* @param {Boolean} [options.autoPong=true] Specifies whether or not to
		*     automatically send a pong in response to a ping
		* @param {Number} [options.backlog=511] The maximum length of the queue of
		*     pending connections
		* @param {Boolean} [options.clientTracking=true] Specifies whether or not to
		*     track clients
		* @param {Number} [options.closeTimeout=30000] Duration in milliseconds to
		*     wait for the closing handshake to finish after `websocket.close()` is
		*     called
		* @param {Function} [options.handleProtocols] A hook to handle protocols
		* @param {String} [options.host] The hostname where to bind the server
		* @param {Number} [options.maxBufferedChunks=262144] The maximum number of
		*     buffered data chunks
		* @param {Number} [options.maxFragments=16384] The maximum number of message
		*     fragments
		* @param {Number} [options.maxPayload=104857600] The maximum allowed message
		*     size
		* @param {Number} [options.maxPendingAutoPongs=60] The maximum number of
		*     pending automatic pongs
		* @param {Boolean} [options.noServer=false] Enable no server mode
		* @param {String} [options.path] Accept only connections matching this path
		* @param {(Boolean|Object)} [options.perMessageDeflate=false] Enable/disable
		*     permessage-deflate
		* @param {Number} [options.port] The port where to bind the server
		* @param {(http.Server|https.Server)} [options.server] A pre-created HTTP/S
		*     server to use
		* @param {Boolean} [options.skipUTF8Validation=false] Specifies whether or
		*     not to skip UTF-8 validation for text and close messages
		* @param {Function} [options.verifyClient] A hook to reject connections
		* @param {Function} [options.WebSocket=WebSocket] Specifies the `WebSocket`
		*     class to use. It must be the `WebSocket` class or class that extends it
		* @param {Function} [callback] A listener for the `listening` event
		*/
		constructor(options, callback) {
			super();
			options = {
				allowSynchronousEvents: true,
				autoPong: true,
				maxBufferedChunks: 262144,
				maxFragments: 16384,
				maxPayload: 0x6400000,
				maxPendingAutoPongs: 60,
				skipUTF8Validation: false,
				perMessageDeflate: false,
				handleProtocols: null,
				clientTracking: true,
				closeTimeout: CLOSE_TIMEOUT,
				verifyClient: null,
				noServer: false,
				backlog: null,
				server: null,
				host: null,
				path: null,
				port: null,
				WebSocket,
				...options
			};
			if (options.port == null && !options.server && !options.noServer || options.port != null && (options.server || options.noServer) || options.server && options.noServer) throw new TypeError("One and only one of the \"port\", \"server\", or \"noServer\" options must be specified");
			if (options.port != null) {
				this._server = http.createServer((req, res) => {
					const body = http.STATUS_CODES[426];
					res.writeHead(426, {
						Connection: "Upgrade",
						"Content-Length": body.length,
						"Content-Type": "text/plain",
						Upgrade: "websocket"
					});
					res.end(body);
				});
				this._server.listen(options.port, options.host, options.backlog, callback);
			} else if (options.server) this._server = options.server;
			if (this._server) {
				const emitConnection = this.emit.bind(this, "connection");
				this._removeListeners = addListeners(this._server, {
					listening: this.emit.bind(this, "listening"),
					error: this.emit.bind(this, "error"),
					upgrade: (req, socket, head) => {
						this.handleUpgrade(req, socket, head, emitConnection);
					}
				});
			}
			if (options.perMessageDeflate === true) options.perMessageDeflate = {};
			if (options.clientTracking) {
				this.clients = /* @__PURE__ */ new Set();
				this._shouldEmitClose = false;
			}
			this.options = options;
			this._state = RUNNING;
		}
		/**
		* Returns the bound address, the address family name, and port of the server
		* as reported by the operating system if listening on an IP socket.
		* If the server is listening on a pipe or UNIX domain socket, the name is
		* returned as a string.
		*
		* @return {(Object|String|null)} The address of the server
		* @public
		*/
		address() {
			if (this.options.noServer) throw new Error("The server is operating in \"noServer\" mode");
			if (!this._server) return null;
			return this._server.address();
		}
		/**
		* Stop the server from accepting new connections and emit the `'close'` event
		* when all existing connections are closed.
		*
		* @param {Function} [cb] A one-time listener for the `'close'` event
		* @public
		*/
		close(cb) {
			if (this._state === CLOSED) {
				if (cb) this.once("close", () => {
					cb(/* @__PURE__ */ new Error("The server is not running"));
				});
				process.nextTick(emitClose, this);
				return;
			}
			if (cb) this.once("close", cb);
			if (this._state === CLOSING) return;
			this._state = CLOSING;
			if (this.options.noServer || this.options.server) {
				if (this._server) {
					this._removeListeners();
					this._removeListeners = this._server = null;
				}
				if (this.clients) {
					if (!this.clients.size) process.nextTick(emitClose, this);
					else this._shouldEmitClose = true;
				} else process.nextTick(emitClose, this);
			} else {
				const server = this._server;
				this._removeListeners();
				this._removeListeners = this._server = null;
				server.close(() => {
					emitClose(this);
				});
			}
		}
		/**
		* See if a given request should be handled by this server instance.
		*
		* @param {http.IncomingMessage} req Request object to inspect
		* @return {Boolean} `true` if the request is valid, else `false`
		* @public
		*/
		shouldHandle(req) {
			if (this.options.path) {
				const index = req.url.indexOf("?");
				if ((index !== -1 ? req.url.slice(0, index) : req.url) !== this.options.path) return false;
			}
			return true;
		}
		/**
		* Handle a HTTP Upgrade request.
		*
		* @param {http.IncomingMessage} req The request object
		* @param {Duplex} socket The network socket between the server and client
		* @param {Buffer} head The first packet of the upgraded stream
		* @param {Function} cb Callback
		* @public
		*/
		handleUpgrade(req, socket, head, cb) {
			socket.on("error", socketOnError);
			const key = req.headers["sec-websocket-key"];
			const upgrade = req.headers.upgrade;
			const version = req.headers["sec-websocket-version"];
			if (req.method !== "GET") {
				abortHandshakeOrEmitwsClientError(this, req, socket, 405, "Invalid HTTP method", { Allow: "GET" });
				return;
			}
			if (upgrade === void 0 || upgrade.toLowerCase() !== "websocket") {
				abortHandshakeOrEmitwsClientError(this, req, socket, 400, "Invalid Upgrade header");
				return;
			}
			if (key === void 0 || !keyRegex.test(key)) {
				abortHandshakeOrEmitwsClientError(this, req, socket, 400, "Missing or invalid Sec-WebSocket-Key header");
				return;
			}
			if (version !== "13" && version !== "8") {
				abortHandshakeOrEmitwsClientError(this, req, socket, 400, "Missing or invalid Sec-WebSocket-Version header", { "Sec-WebSocket-Version": "13, 8" });
				return;
			}
			if (!this.shouldHandle(req)) {
				abortHandshake(socket, 400);
				return;
			}
			const secWebSocketProtocol = req.headers["sec-websocket-protocol"];
			let protocols = /* @__PURE__ */ new Set();
			if (secWebSocketProtocol !== void 0) try {
				protocols = subprotocol.parse(secWebSocketProtocol);
			} catch (err) {
				abortHandshakeOrEmitwsClientError(this, req, socket, 400, "Invalid Sec-WebSocket-Protocol header");
				return;
			}
			const secWebSocketExtensions = req.headers["sec-websocket-extensions"];
			const extensions = {};
			if (this.options.perMessageDeflate && secWebSocketExtensions !== void 0) {
				const perMessageDeflate = new PerMessageDeflate({
					...this.options.perMessageDeflate,
					isServer: true,
					maxPayload: this.options.maxPayload
				});
				try {
					const offers = extension.parse(secWebSocketExtensions);
					if (offers[PerMessageDeflate.extensionName]) {
						perMessageDeflate.accept(offers[PerMessageDeflate.extensionName]);
						extensions[PerMessageDeflate.extensionName] = perMessageDeflate;
					}
				} catch (err) {
					abortHandshakeOrEmitwsClientError(this, req, socket, 400, "Invalid or unacceptable Sec-WebSocket-Extensions header");
					return;
				}
			}
			if (this.options.verifyClient) {
				const info = {
					origin: req.headers[`${version === "8" ? "sec-websocket-origin" : "origin"}`],
					secure: !!(req.socket.authorized || req.socket.encrypted),
					req
				};
				if (this.options.verifyClient.length === 2) {
					this.options.verifyClient(info, (verified, code, message, headers) => {
						if (!verified) return abortHandshake(socket, code || 401, message, headers);
						this.completeUpgrade(extensions, key, protocols, req, socket, head, cb);
					});
					return;
				}
				if (!this.options.verifyClient(info)) return abortHandshake(socket, 401);
			}
			this.completeUpgrade(extensions, key, protocols, req, socket, head, cb);
		}
		/**
		* Upgrade the connection to WebSocket.
		*
		* @param {Object} extensions The accepted extensions
		* @param {String} key The value of the `Sec-WebSocket-Key` header
		* @param {Set} protocols The subprotocols
		* @param {http.IncomingMessage} req The request object
		* @param {Duplex} socket The network socket between the server and client
		* @param {Buffer} head The first packet of the upgraded stream
		* @param {Function} cb Callback
		* @throws {Error} If called more than once with the same socket
		* @private
		*/
		completeUpgrade(extensions, key, protocols, req, socket, head, cb) {
			if (!socket.readable || !socket.writable) return socket.destroy();
			if (socket[kWebSocket]) throw new Error("server.handleUpgrade() was called more than once with the same socket, possibly due to a misconfiguration");
			if (this._state > RUNNING) return abortHandshake(socket, 503);
			const headers = [
				"HTTP/1.1 101 Switching Protocols",
				"Upgrade: websocket",
				"Connection: Upgrade",
				`Sec-WebSocket-Accept: ${createHash("sha1").update(key + GUID).digest("base64")}`
			];
			const ws = new this.options.WebSocket(null, void 0, this.options);
			if (protocols.size) {
				const protocol = this.options.handleProtocols ? this.options.handleProtocols(protocols, req) : protocols.values().next().value;
				if (protocol) {
					headers.push(`Sec-WebSocket-Protocol: ${protocol}`);
					ws._protocol = protocol;
				}
			}
			if (extensions[PerMessageDeflate.extensionName]) {
				const params = extensions[PerMessageDeflate.extensionName].params;
				const value = extension.format({ [PerMessageDeflate.extensionName]: [params] });
				headers.push(`Sec-WebSocket-Extensions: ${value}`);
				ws._extensions = extensions;
			}
			this.emit("headers", headers, req);
			socket.write(headers.concat("\r\n").join("\r\n"));
			socket.removeListener("error", socketOnError);
			ws.setSocket(socket, head, {
				allowSynchronousEvents: this.options.allowSynchronousEvents,
				maxBufferedChunks: this.options.maxBufferedChunks,
				maxFragments: this.options.maxFragments,
				maxPayload: this.options.maxPayload,
				skipUTF8Validation: this.options.skipUTF8Validation
			});
			if (this.clients) {
				this.clients.add(ws);
				ws.on("close", () => {
					this.clients.delete(ws);
					if (this._shouldEmitClose && !this.clients.size) process.nextTick(emitClose, this);
				});
			}
			cb(ws, req);
		}
	};
	module.exports = WebSocketServer;
	/**
	* Add event listeners on an `EventEmitter` using a map of <event, listener>
	* pairs.
	*
	* @param {EventEmitter} server The event emitter
	* @param {Object.<String, Function>} map The listeners to add
	* @return {Function} A function that will remove the added listeners when
	*     called
	* @private
	*/
	function addListeners(server, map) {
		for (const event of Object.keys(map)) server.on(event, map[event]);
		return function removeListeners() {
			for (const event of Object.keys(map)) server.removeListener(event, map[event]);
		};
	}
	/**
	* Emit a `'close'` event on an `EventEmitter`.
	*
	* @param {EventEmitter} server The event emitter
	* @private
	*/
	function emitClose(server) {
		server._state = CLOSED;
		server.emit("close");
	}
	/**
	* Handle socket errors.
	*
	* @private
	*/
	function socketOnError() {
		this.destroy();
	}
	/**
	* Close the connection when preconditions are not fulfilled.
	*
	* @param {Duplex} socket The socket of the upgrade request
	* @param {Number} code The HTTP response status code
	* @param {String} [message] The HTTP response body
	* @param {Object} [headers] Additional HTTP response headers
	* @private
	*/
	function abortHandshake(socket, code, message, headers) {
		message = message || http.STATUS_CODES[code];
		headers = {
			Connection: "close",
			"Content-Type": "text/html",
			"Content-Length": Buffer.byteLength(message),
			...headers
		};
		socket.once("finish", socket.destroy);
		socket.end(`HTTP/1.1 ${code} ${http.STATUS_CODES[code]}\r\n` + Object.keys(headers).map((h) => `${h}: ${headers[h]}`).join("\r\n") + "\r\n\r\n" + message);
	}
	/**
	* Emit a `'wsClientError'` event on a `WebSocketServer` if there is at least
	* one listener for it, otherwise call `abortHandshake()`.
	*
	* @param {WebSocketServer} server The WebSocket server
	* @param {http.IncomingMessage} req The request object
	* @param {Duplex} socket The socket of the upgrade request
	* @param {Number} code The HTTP response status code
	* @param {String} message The HTTP response body
	* @param {Object} [headers] The HTTP response headers
	* @private
	*/
	function abortHandshakeOrEmitwsClientError(server, req, socket, code, message, headers) {
		if (server.listenerCount("wsClientError")) {
			const err = new Error(message);
			Error.captureStackTrace(err, abortHandshakeOrEmitwsClientError);
			server.emit("wsClientError", err, socket, req);
		} else abortHandshake(socket, code, message, headers);
	}
}));
require_stream();
require_extension();
require_permessage_deflate();
require_receiver();
require_sender();
require_subprotocol();
var import_websocket = /* @__PURE__ */ __toESM(require_websocket(), 1);
require_websocket_server();
var wrapper_default = import_websocket.default;
// node_modules/@elgato/streamdeck/dist/common/version.js
/**
* Provides information for a version, as parsed from a string denoted as a collection of numbers separated by a period, for example `1.45.2`, `4.0.2.13098`. Parsing is opinionated
* and strings should strictly conform to the format `{major}[.{minor}[.{patch}[.{build}]]]`; version numbers that form the version are optional, and when `undefined` will default to
* 0, for example the `minor`, `patch`, or `build` number may be omitted.
*
* NB: This implementation should be considered fit-for-purpose, and should be used sparing.
*/
var Version = class {
	/**
	* Build version number.
	*/
	build;
	/**
	* Major version number.
	*/
	major;
	/**
	* Minor version number.
	*/
	minor;
	/**
	* Patch version number.
	*/
	patch;
	/**
	* Initializes a new instance of the {@link Version} class.
	* @param value Value to parse the version from.
	*/
	constructor(value) {
		const result = value.match(/^(0|[1-9]\d*)(?:\.(0|[1-9]\d*))?(?:\.(0|[1-9]\d*))?(?:\.(0|[1-9]\d*))?$/);
		if (result === null) throw new Error(`Invalid format; expected "{major}[.{minor}[.{patch}[.{build}]]]" but was "${value}"`);
		[, this.major = 0, this.minor = 0, this.patch = 0, this.build = 0] = result.map((value) => parseInt(value) || 0);
	}
	/**
	* Compares this instance to the {@link other} {@link Version}.
	* @param other The {@link Version} to compare to.
	* @returns `-1` when this instance is less than the {@link other}, `1` when this instance is greater than {@link other}, otherwise `0`.
	*/
	compareTo(other) {
		for (const segment of [
			"major",
			"minor",
			"build",
			"patch"
		]) if (this[segment] < other[segment]) return -1;
		else if (this[segment] > other[segment]) return 1;
		return 0;
	}
	/** @inheritdoc */
	toString() {
		return `${this.major}.${this.minor}`;
	}
};
// node_modules/@elgato/utils/dist/logging/console-target.js
/**
* Provides a {@link LogTarget} that logs to the console.
*/
var ConsoleTarget = class {
	/**
	* @inheritdoc
	*/
	write(entry) {
		switch (entry.level) {
			case "error":
				console.error(...entry.data);
				break;
			case "warn":
				console.warn(...entry.data);
				break;
			default: console.log(...entry.data);
		}
	}
};
// node_modules/@elgato/utils/dist/logging/format.js
var EOL = "\n";
/**
* Creates a new string log entry formatter.
* @param opts Options that defines the type for the formatter.
* @returns The string {@link LogEntryFormatter}.
*/
function stringFormatter(opts) {
	if (opts?.dataOnly) return ({ data }) => `${reduce(data)}`;
	else return (entry) => {
		const { data, level, scope } = entry;
		let prefix = `${(/* @__PURE__ */ new Date()).toISOString()} ${level.toUpperCase().padEnd(5)} `;
		if (scope) prefix += `${scope}: `;
		return `${prefix}${reduce(data)}`;
	};
}
/**
* Stringifies the provided data parameters that make up the log entry.
* @param data Data parameters.
* @returns The data represented as a single `string`.
*/
function reduce(data) {
	let result = "";
	let previousWasError = false;
	for (const value of data) {
		if (typeof value === "object" && value instanceof Error) {
			result += `${EOL}${value.stack}`;
			previousWasError = true;
			continue;
		}
		if (previousWasError) {
			result += EOL;
			previousWasError = false;
		}
		result += typeof value === "object" ? JSON.stringify(value) : value;
		result += " ";
	}
	return result.trimEnd();
}
// node_modules/@elgato/utils/dist/logging/level.js
/**
* Gets the priority of the specified log level as a number; low numbers signify a higher priority.
* @param level Log level.
* @returns The priority as a number.
*/
function defcon(level) {
	switch (level) {
		case "error": return 0;
		case "warn": return 1;
		case "info": return 2;
		case "debug": return 3;
		default: return 4;
	}
}
// node_modules/@elgato/utils/dist/logging/logger.js
/**
* Logger capable of forwarding messages to a {@link LogTarget}.
*/
var Logger = class Logger {
	/**
	* Backing field for the {@link Logger.level}.
	*/
	#level;
	/**
	* Options that define the loggers behavior.
	*/
	#options;
	/**
	* Scope associated with this {@link Logger}.
	*/
	#scope;
	/**
	* Initializes a new instance of the {@link Logger} class.
	* @param opts Options that define the loggers behavior.
	*/
	constructor(opts) {
		this.#options = {
			minimumLevel: "trace",
			...opts
		};
		this.#scope = this.#options.scope === void 0 || this.#options.scope.trim() === "" ? "" : this.#options.scope;
		if (typeof this.#options.level !== "function") this.setLevel(this.#options.level);
	}
	/**
	* Gets the {@link LogLevel}.
	* @returns The {@link LogLevel}.
	*/
	get level() {
		if (this.#level !== void 0) return this.#level;
		return typeof this.#options.level === "function" ? this.#options.level() : this.#options.level;
	}
	/**
	* Creates a scoped logger with the given {@link scope}; logs created by scoped-loggers include their scope to enable their source to be easily identified.
	* @param scope Value that represents the scope of the new logger.
	* @returns The scoped logger, or this instance when {@link scope} is not defined.
	*/
	createScope(scope) {
		scope = scope.trim();
		if (scope === "") return this;
		return new Logger({
			...this.#options,
			level: () => this.level,
			scope: this.#options.scope ? `${this.#options.scope}->${scope}` : scope
		});
	}
	/**
	* Writes the arguments as a debug log entry.
	* @param data Message or data to log.
	* @returns This instance for chaining.
	*/
	debug(...data) {
		return this.write({
			level: "debug",
			data,
			scope: this.#scope
		});
	}
	/**
	* Writes the arguments as error log entry.
	* @param data Message or data to log.
	* @returns This instance for chaining.
	*/
	error(...data) {
		return this.write({
			level: "error",
			data,
			scope: this.#scope
		});
	}
	/**
	* Writes the arguments as an info log entry.
	* @param data Message or data to log.
	* @returns This instance for chaining.
	*/
	info(...data) {
		return this.write({
			level: "info",
			data,
			scope: this.#scope
		});
	}
	/**
	* Sets the log-level that determines which logs should be written. The specified level will be inherited by all scoped loggers unless they have log-level explicitly defined.
	* @param level The log-level that determines which logs should be written; when `undefined`, the level will be inherited from the parent logger, or default to the environment level.
	* @returns This instance for chaining.
	*/
	setLevel(level) {
		if (level !== void 0 && defcon(level) > defcon(this.#options.minimumLevel)) this.#level = "info";
		else this.#level = level;
		return this;
	}
	/**
	* Writes the arguments as a trace log entry.
	* @param data Message or data to log.
	* @returns This instance for chaining.
	*/
	trace(...data) {
		return this.write({
			level: "trace",
			data,
			scope: this.#scope
		});
	}
	/**
	* Writes the arguments as a warning log entry.
	* @param data Message or data to log.
	* @returns This instance for chaining.
	*/
	warn(...data) {
		return this.write({
			level: "warn",
			data,
			scope: this.#scope
		});
	}
	/**
	* Writes the log entry.
	* @param entry Log entry to write.
	* @returns This instance for chaining.
	*/
	write(entry) {
		if (defcon(entry.level) <= defcon(this.level)) this.#options.targets.forEach((t) => t.write(entry));
		return this;
	}
};
// node_modules/@elgato/utils/dist/logging/node/file-target.js
/**
* Provides a {@link LogTarget} capable of logging to a local file system.
*/
var FileTarget = class {
	/**
	* File path where logs will be written.
	*/
	#filePath;
	/**
	* Options that defines how logs should be written to the local file system.
	*/
	#options;
	/**
	* Current size of the logs that have been written to the {@link FileTarget.#filePath}.
	*/
	#size = 0;
	/**
	* Number of log entries that could not be written, and have not yet been reported in the log file.
	*/
	#dropped = 0;
	/**
	* Initializes a new instance of the {@link FileTarget} class.
	* @param options Options that defines how logs should be written to the local file system.
	*/
	constructor(options) {
		this.#options = options;
		this.#filePath = this.getLogFilePath();
		this.reIndex();
	}
	/**
	* Writes the log entry to the log file. A log entry that cannot be written, for example because the disk is
	* full or the file is read-only, is dropped rather than thrown to the caller; the number of dropped entries
	* is written to the log file once writing succeeds again.
	* @param entry The log entry to write.
	*/
	write(entry) {
		let msg = this.#options.format(entry);
		if (this.#dropped > 0) msg = `${this.#options.format(this.getDroppedEntry())}\n${msg}`;
		if (!this.tryAppend(msg + "\n")) {
			this.#dropped++;
			return;
		}
		this.#dropped = 0;
		this.#size += msg.length;
		if (this.#size >= this.#options.maxSize) {
			this.reIndex();
			this.#size = 0;
		}
	}
	/**
	* Gets the log entry that reports the number of log entries that were dropped.
	* @returns The log entry.
	*/
	getDroppedEntry() {
		const count = this.#dropped;
		return {
			data: [`${count} log ${count === 1 ? "entry was" : "entries were"} dropped because the log file could not be written.`],
			level: "warn",
			scope: ""
		};
	}
	/**
	* Gets the file path to an indexed log file.
	* @param index Optional index of the log file to be included as part of the file name.
	* @returns File path that represents the indexed log file.
	*/
	getLogFilePath(index = 0) {
		return path.join(this.#options.dest, `${this.#options.fileName}.${index}.log`);
	}
	/**
	* Gets the log files associated with this file target, including past and present.
	* @returns Log file entries.
	*/
	getLogFiles() {
		const regex = /^\.(\d+)\.log$/;
		return fs.readdirSync(this.#options.dest, { withFileTypes: true }).reduce((prev, entry) => {
			if (entry.isDirectory() || entry.name.indexOf(this.#options.fileName) < 0) return prev;
			const logIndex = entry.name.substring(this.#options.fileName.length).match(regex)?.[1];
			if (!logIndex) return prev;
			prev.push({
				path: path.join(this.#options.dest, entry.name),
				index: parseInt(logIndex)
			});
			return prev;
		}, []).sort(({ index: a }, { index: b }) => {
			return a < b ? -1 : a > b ? 1 : 0;
		});
	}
	/**
	* Re-indexes the existing log files associated with this file target, removing old log files whose
	* index exceeds the `maxFileCount`, and renaming the remaining log files, leaving index "0" free
	* for a new log file.
	*/
	reIndex() {
		if (!fs.existsSync(this.#options.dest)) {
			fs.mkdirSync(this.#options.dest, { recursive: true });
			return;
		}
		const logFiles = this.getLogFiles();
		for (let i = logFiles.length - 1; i >= 0; i--) {
			const log = logFiles[i];
			if (!log) continue;
			if (i >= this.#options.maxFileCount - 1) fs.rmSync(log.path);
			else fs.renameSync(log.path, this.getLogFilePath(i + 1));
		}
	}
	/**
	* Appends the data to the log file.
	* @param data Data to append.
	* @returns `true` when the data was written; otherwise `false`.
	*/
	tryAppend(data) {
		let fd;
		try {
			fd = fs.openSync(this.#filePath, "a");
			fs.writeSync(fd, data);
			return true;
		} catch {
			return false;
		} finally {
			if (fd !== void 0) try {
				fs.closeSync(fd);
			} catch {}
		}
	}
};
// node_modules/@elgato/streamdeck/dist/common/utils.js
var __isDebugMode = void 0;
/**
* Determines whether the current plugin is running in a debug environment; this is determined by the command-line arguments supplied to the plugin by Stream. Specifically, the result
* is `true` when  either `--inspect`, `--inspect-brk` or `--inspect-port` are present as part of the processes' arguments.
* @returns `true` when the plugin is running in debug mode; otherwise `false`.
*/
function isDebugMode() {
	if (__isDebugMode === void 0) __isDebugMode = process.execArgv.some((arg) => {
		const name = arg.split("=")[0];
		return name === "--inspect" || name === "--inspect-brk" || name === "--inspect-port";
	});
	return __isDebugMode;
}
/**
* Gets the plugin's unique-identifier from the current working directory.
* @returns The plugin's unique-identifier.
*/
function getPluginUUID() {
	const name = path.basename(process.cwd());
	const suffixIndex = name.lastIndexOf(".sdPlugin");
	return suffixIndex < 0 ? name : name.substring(0, suffixIndex);
}
// node_modules/@elgato/streamdeck/dist/logging/index.js
var targets = [new FileTarget({
	dest: path.join(cwd(), "logs"),
	fileName: getPluginUUID(),
	format: stringFormatter(),
	maxFileCount: 10,
	maxSize: 52428800
})];
if (isDebugMode()) targets.splice(0, 0, new ConsoleTarget());
/**
* Logger responsible for capturing log messages.
*/
var logger = new Logger({
	level: isDebugMode() ? "debug" : "info",
	minimumLevel: isDebugMode() ? "trace" : "debug",
	targets
});
process.once("uncaughtException", (err) => {
	try {
		logger.error("Process encountered uncaught exception", err);
	} catch {}
});
// node_modules/@elgato/streamdeck/dist/connection.js
/**
* Provides a connection between the plugin and the Stream Deck allowing for messages to be sent and received.
*/
var Connection = class extends EventEmitter {
	/**
	* Private backing field for {@link Connection.registrationParameters}.
	*/
	_registrationParameters;
	/**
	* Private backing field for {@link Connection.version}.
	*/
	_version;
	/**
	* Used to ensure {@link Connection.connect} is invoked as a singleton; `false` when a connection is occurring or established.
	*/
	canConnect = true;
	/**
	* Underlying web socket connection.
	*/
	connection = withResolvers();
	/**
	* Logger scoped to the connection.
	*/
	logger = logger.createScope("Connection");
	/**
	* Underlying connection information provided to the plugin to establish a connection with Stream Deck.
	* @returns The registration parameters.
	*/
	get registrationParameters() {
		return this._registrationParameters ??= this.getRegistrationParameters();
	}
	/**
	* Version of Stream Deck this instance is connected to.
	* @returns The version.
	*/
	get version() {
		return this._version ??= new Version(this.registrationParameters.info.application.version);
	}
	/**
	* Establishes a connection with the Stream Deck, allowing for the plugin to send and receive messages.
	* @returns A promise that is resolved when a connection has been established.
	*/
	async connect() {
		if (this.canConnect) {
			this.canConnect = false;
			const webSocket = new wrapper_default(`ws://127.0.0.1:${this.registrationParameters.port}`);
			webSocket.onmessage = (ev) => this.tryEmit(ev);
			webSocket.onopen = () => {
				webSocket.send(JSON.stringify({
					event: this.registrationParameters.registerEvent,
					uuid: this.registrationParameters.pluginUUID
				}));
				this.connection.resolve(webSocket);
				this.emit("connected", this.registrationParameters.info);
			};
		}
		await this.connection.promise;
	}
	/**
	* Sends the commands to the Stream Deck, once the connection has been established and registered.
	* @param command Command being sent.
	* @returns `Promise` resolved when the command is sent to Stream Deck.
	*/
	async send(command) {
		const connection = await this.connection.promise;
		const message = JSON.stringify(command);
		this.logger.trace(message);
		connection.send(message);
	}
	/**
	* Gets the registration parameters, provided by Stream Deck, that provide information to the plugin, including how to establish a connection.
	* @returns Parsed registration parameters.
	*/
	getRegistrationParameters() {
		const params = {
			port: void 0,
			info: void 0,
			pluginUUID: void 0,
			registerEvent: void 0
		};
		const scopedLogger = logger.createScope("RegistrationParameters");
		for (let i = 0; i < process.argv.length - 1; i++) {
			const param = process.argv[i];
			const value = process.argv[++i];
			if (value === void 0) break;
			switch (param) {
				case RegistrationParameter.Port:
					scopedLogger.debug(`port=${value}`);
					params.port = value;
					break;
				case RegistrationParameter.PluginUUID:
					scopedLogger.debug(`pluginUUID=${value}`);
					params.pluginUUID = value;
					break;
				case RegistrationParameter.RegisterEvent:
					scopedLogger.debug(`registerEvent=${value}`);
					params.registerEvent = value;
					break;
				case RegistrationParameter.Info:
					scopedLogger.debug(`info=${value}`);
					params.info = JSON.parse(value);
					break;
				default: i--;
			}
		}
		const invalidArgs = [];
		const validate = (name, value) => {
			if (value === void 0) invalidArgs.push(name);
		};
		validate(RegistrationParameter.Port, params.port);
		validate(RegistrationParameter.PluginUUID, params.pluginUUID);
		validate(RegistrationParameter.RegisterEvent, params.registerEvent);
		validate(RegistrationParameter.Info, params.info);
		if (invalidArgs.length > 0) throw new Error(`Unable to establish a connection with Stream Deck, missing command line arguments: ${invalidArgs.join(", ")}`);
		return params;
	}
	/**
	* Attempts to emit the {@link ev} that was received from the {@link Connection.connection}.
	* @param ev Event message data received from Stream Deck.
	*/
	tryEmit(ev) {
		try {
			const message = JSON.parse(ev.data.toString());
			if (message.event) {
				this.logger.trace(ev.data.toString());
				this.emit(message.event, message);
			} else this.logger.warn(`Received unknown message: ${ev.data}`);
		} catch (err) {
			this.logger.error(`Failed to parse message: ${ev.data}`, err);
		}
	}
};
var connection = new Connection();
// node_modules/@elgato/streamdeck/dist/events/event.js
/**
* Provides information for events received from Stream Deck.
*/
var Event = class {
	/**
	* Event that occurred.
	*/
	type;
	/**
	* Initializes a new instance of the {@link Event} class.
	* @param source Source of the event, i.e. the original message from Stream Deck.
	*/
	constructor(source) {
		this.type = source.event;
	}
};
// node_modules/@elgato/streamdeck/dist/events/action-event.js
/**
* Provides information for an event relating to an action.
*/
var ActionWithoutPayloadEvent = class extends Event {
	action;
	/**
	* Initializes a new instance of the {@link ActionWithoutPayloadEvent} class.
	* @param action Action that raised the event.
	* @param source Source of the event, i.e. the original message from Stream Deck.
	*/
	constructor(action, source) {
		super(source);
		this.action = action;
	}
};
/**
* Provides information for an event relating to an action.
*/
var ActionEvent = class extends ActionWithoutPayloadEvent {
	/**
	* Provides additional information about the event that occurred, e.g. how many `ticks` the dial was rotated, the current `state` of the action, etc.
	*/
	payload;
	/**
	* Initializes a new instance of the {@link ActionEvent} class.
	* @param action Action that raised the event.
	* @param source Source of the event, i.e. the original message from Stream Deck.
	*/
	constructor(action, source) {
		super(action, source);
		this.payload = source.payload;
	}
};
// node_modules/@elgato/streamdeck/dist/manifest.js
var manifest$1 = new Lazy(() => {
	const path = join(process.cwd(), "manifest.json");
	if (!existsSync(path)) throw new Error("Failed to read manifest.json as the file does not exist.");
	try {
		return JSON.parse(readFileSync(path, {
			encoding: "utf-8",
			flag: "r"
		}).toString());
	} catch (e) {
		if (e instanceof SyntaxError) return null;
		else throw e;
	}
});
var softwareMinimumVersion = new Lazy(() => {
	if (manifest$1.value === null) return null;
	return new Version(manifest$1.value.Software.MinimumVersion);
});
/**
* Gets the minimum version that the plugin requires.
* @returns Minimum required version; otherwise `null` when the plugin is DRM protected.
*/
function getSoftwareMinimumVersion() {
	return softwareMinimumVersion.value;
}
/**
* Gets the manifest associated with the plugin.
* @returns The manifest; otherwise `null` when the plugin is DRM protected.
*/
function getManifest() {
	return manifest$1.value;
}
// node_modules/@elgato/streamdeck/dist/actions/cache.js
/**
* Provides a cache for action settings, keyed by action instance identifier.
*/
var SettingsCache = class {
	/**
	* Underlying map of action ID to cached settings.
	*/
	#entries = /* @__PURE__ */ new Map();
	/**
	* Clears the cached settings.
	*/
	clear() {
		this.#entries.clear();
	}
	/**
	* Removes the cached settings for the specified action.
	* @param id Action instance identifier.
	*/
	delete(id) {
		this.#entries.delete(id);
	}
	/**
	* Gets the cached settings for the specified action.
	* @param id Action instance identifier.
	* @returns The cached settings when present; otherwise `undefined`.
	*/
	get(id) {
		const settings = this.#entries.get(id);
		return settings !== void 0 ? structuredClone(settings) : void 0;
	}
	/**
	* Sets the cached settings for the specified action.
	* @param id Action instance identifier.
	* @param settings The settings to cache.
	*/
	set(id, settings) {
		this.#entries.set(id, structuredClone(settings));
	}
};
/**
* Singleton instance of the settings cache.
*/
var settingsCache = new SettingsCache();
// node_modules/@elgato/streamdeck/dist/actions/config.js
/**
* Configuration shared by action components that must not depend on the plugin settings module.
*/
var actionConfig = { 
/**
* Determines the behavior of when `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are fired.
*
* - `false` (default) — `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are only fired
* after the settings are updated within the property inspector.
* - `true` — `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are fired after the settings
* are updated within the property inspector, and after calling `action.getSettings()` and
* `streamDeck.settings.getGlobalSettings()` respectively.
*
* This option replaces `useExperimentalMessageIdentifiers`, with inverted behavior.
*/
useLegacySettingsBehavior: false };
// node_modules/@elgato/streamdeck/dist/actions/store.js
var __items$1 = /* @__PURE__ */ new Map();
/**
* Provides a read-only store of Stream Deck actions.
*/
var ReadOnlyActionStore = class extends Enumerable {
	/**
	* Initializes a new instance of the {@link ReadOnlyActionStore}.
	*/
	constructor() {
		super(__items$1);
	}
	/**
	* Gets the action with the specified identifier.
	* @param id Identifier of action to search for.
	* @returns The action, when present; otherwise `undefined`.
	*/
	getActionById(id) {
		return __items$1.get(id);
	}
};
/**
* Provides a store of Stream Deck actions.
*/
var ActionStore = class extends ReadOnlyActionStore {
	/**
	* Deletes the action from the store.
	* @param id The action's identifier.
	*/
	delete(id) {
		__items$1.delete(id);
	}
	/**
	* Adds the action to the store.
	* @param action The action.
	*/
	set(action) {
		__items$1.set(action.id, action);
	}
};
/**
* Singleton instance of the action store.
*/
var actionStore = new ActionStore();
// node_modules/@elgato/streamdeck/dist/events/application-event.js
/**
* Provides information for events relating to an application.
*/
var ApplicationEvent = class extends Event {
	/**
	* Monitored application that was launched/terminated.
	*/
	application;
	/**
	* Initializes a new instance of the {@link ApplicationEvent} class.
	* @param source Source of the event, i.e. the original message from Stream Deck.
	*/
	constructor(source) {
		super(source);
		this.application = source.payload.application;
	}
};
// node_modules/@elgato/streamdeck/dist/events/device-event.js
/**
* Provides information for events relating to a device.
*/
var DeviceEvent = class extends Event {
	device;
	/**
	* Initializes a new instance of the {@link DeviceEvent} class.
	* @param source Source of the event, i.e. the original message from Stream Deck.
	* @param device Device that event is associated with.
	*/
	constructor(source, device) {
		super(source);
		this.device = device;
	}
};
// node_modules/@elgato/streamdeck/dist/events/deep-link-event.js
/**
* Event information received from Stream Deck as part of a deep-link message being routed to the plugin.
*/
var DidReceiveDeepLinkEvent = class extends Event {
	/**
	* Deep-link URL routed from Stream Deck.
	*/
	url;
	/**
	* Initializes a new instance of the {@link DidReceiveDeepLinkEvent} class.
	* @param source Source of the event, i.e. the original message from Stream Deck.
	*/
	constructor(source) {
		super(source);
		this.url = new DeepLinkURL(source.payload.url);
	}
};
var PREFIX$1 = "streamdeck://";
/**
* Provides information associated with a URL received as part of a deep-link message, conforming to the URI syntax defined within RFC-3986 (https://datatracker.ietf.org/doc/html/rfc3986#section-3).
*/
var DeepLinkURL = class DeepLinkURL {
	/**
	* Fragment of the URL, with the number sign (#) omitted. For example, a URL of "/test#heading" would result in a {@link DeepLinkURL.fragment} of "heading".
	*/
	fragment;
	/**
	* Original URL. For example, a URL of "/test?one=two#heading" would result in a {@link DeepLinkURL.href} of "/test?one=two#heading".
	*/
	href;
	/**
	* Path of the URL; the full URL with the query and fragment omitted. For example, a URL of "/test?one=two#heading" would result in a {@link DeepLinkURL.path} of "/test".
	*/
	path;
	/**
	* Query of the URL, with the question mark (?) omitted. For example, a URL of "/test?name=elgato&key=123" would result in a {@link DeepLinkURL.query} of "name=elgato&key=123".
	* See also {@link DeepLinkURL.queryParameters}.
	*/
	query;
	/**
	* Query string parameters parsed from the URL. See also {@link DeepLinkURL.query}.
	*/
	queryParameters;
	/**
	* Initializes a new instance of the {@link DeepLinkURL} class.
	* @param url URL of the deep-link, with the schema and authority omitted.
	*/
	constructor(url) {
		const refUrl = new URL(`${PREFIX$1}${url}`);
		this.fragment = refUrl.hash.substring(1);
		this.href = refUrl.href.substring(13);
		this.path = DeepLinkURL.parsePath(this.href);
		this.query = refUrl.search.substring(1);
		this.queryParameters = refUrl.searchParams;
	}
	/**
	* Parses the {@link DeepLinkURL.path} from the specified {@link href}.
	* @param href Partial URL that contains the path to parse.
	* @returns The path of the URL.
	*/
	static parsePath(href) {
		const indexOf = (char) => {
			const index = href.indexOf(char);
			return index >= 0 ? index : href.length;
		};
		return href.substring(0, Math.min(indexOf("?"), indexOf("#")));
	}
};
// node_modules/@elgato/streamdeck/dist/events/global-settings-event.js
/**
* Provides event information for when the plugin received the global settings.
*/
var DidReceiveGlobalSettingsEvent = class extends Event {
	/**
	* Settings associated with the event.
	*/
	settings;
	/**
	* Initializes a new instance of the {@link DidReceiveGlobalSettingsEvent} class.
	* @param source Source of the event, i.e. the original message from Stream Deck.
	*/
	constructor(source) {
		super(source);
		this.settings = source.payload.settings;
	}
};
// node_modules/@elgato/streamdeck/dist/events/ui-message-event.js
/**
* Provides information for an event triggered by a message being sent to the plugin, from the property inspector.
*/
var SendToPluginEvent = class extends Event {
	action;
	/**
	* Payload sent from the property inspector.
	*/
	payload;
	/**
	* Initializes a new instance of the {@link SendToPluginEvent} class.
	* @param action Action that raised the event.
	* @param source Source of the event, i.e. the original message from Stream Deck.
	*/
	constructor(action, source) {
		super(source);
		this.action = action;
		this.payload = source.payload;
	}
};
// node_modules/@elgato/streamdeck/dist/validation.js
/**
* Validates the {@link streamDeckVersion} and manifest's `Software.MinimumVersion` are at least the {@link minimumVersion};
* when the version is not fulfilled, an error is thrown with the {@link feature} formatted into the message.
* @param minimumVersion Minimum required version.
* @param streamDeckVersion Actual application version.
* @param feature Feature that requires the version.
*/
function requiresVersion(minimumVersion, streamDeckVersion, feature) {
	const required = {
		major: Math.floor(minimumVersion),
		minor: Number(minimumVersion.toString().split(".").at(1) ?? 0),
		patch: 0,
		build: 0
	};
	if (streamDeckVersion.compareTo(required) === -1) throw new Error(`[ERR_NOT_SUPPORTED]: ${feature} requires Stream Deck version ${required.major}.${required.minor} or higher, but current version is ${streamDeckVersion.major}.${streamDeckVersion.minor}; please update Stream Deck and the "Software.MinimumVersion" in the plugin's manifest to "${required.major}.${required.minor}" or higher.`);
	const softwareMinimumVersion = getSoftwareMinimumVersion();
	if (softwareMinimumVersion !== null && softwareMinimumVersion.compareTo(required) === -1) throw new Error(`[ERR_NOT_SUPPORTED]: ${feature} requires Stream Deck version ${required.major}.${required.minor} or higher; please update the "Software.MinimumVersion" in the plugin's manifest to "${required.major}.${required.minor}" or higher.`);
}
// node_modules/@elgato/streamdeck/dist/settings.js
var settings = {
	/**
	* Determines the behavior of when `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are fired.
	*
	* - `false` (default) — `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are only fired
	* after the settings are updated within the property inspector.
	* - `true` — `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are fired after the settings
	* are updated within the property inspector, and after calling `action.getSettings()` and
	* `streamDeck.settings.getGlobalSettings()` respectively.
	*
	* This option replaces `useExperimentalMessageIdentifiers`, with inverted behavior.
	*/
	get useLegacySettingsBehavior() {
		return actionConfig.useLegacySettingsBehavior;
	},
	/**
	* Determines the behavior of when `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are fired.
	*
	* - `false` (default) — `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are only fired
	* after the settings are updated within the property inspector.
	* - `true` — `onDidReceiveSettings` and `onDidReceiveGlobalSettings` are fired after the settings
	* are updated within the property inspector, and after calling `action.getSettings()` and
	* `streamDeck.settings.getGlobalSettings()` respectively.
	*
	* This option replaces `useExperimentalMessageIdentifiers`, with inverted behavior.
	*/
	set useLegacySettingsBehavior(value) {
		const prev = actionConfig.useLegacySettingsBehavior;
		if (prev === value) return;
		try {
			actionConfig.useLegacySettingsBehavior = value;
			validateSettingsBehavior();
			settingsCache.clear();
		} catch (err) {
			actionConfig.useLegacySettingsBehavior = prev;
			throw err;
		}
	},
	/**
	* Gets the global settings associated with the plugin.
	* @template T The type of global settings associated with the plugin.
	* @returns Promise containing the plugin's global settings.
	*/
	getGlobalSettings: () => {
		return new Promise((resolve) => {
			connection.once("didReceiveGlobalSettings", (ev) => resolve(ev.payload.settings));
			connection.send({
				event: "getGlobalSettings",
				context: connection.registrationParameters.pluginUUID,
				id: randomUUID()
			});
		});
	},
	/**
	* Occurs when the global settings are updated within the property inspector.
	*
	* When `streamDeck.settings.useLegacySettingsBehavior` is set to `true`, this event will also
	* occur when calling `getGlobalSettings()`.
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that removes the listener.
	*/
	onDidReceiveGlobalSettings: (listener) => {
		return connection.disposableOn("didReceiveGlobalSettings", (ev) => {
			if (!settings.useLegacySettingsBehavior && ev.id) return;
			listener(new DidReceiveGlobalSettingsEvent(ev));
		});
	},
	/**
	* Occurs when the settings, associated with an action, are updated within the property inspector.
	*
	* When `streamDeck.settings.useLegacySettingsBehavior` is set to `true`, this event will also
	* occur when calling `getSettings()` on an action.
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that removes the listener.
	*/
	onDidReceiveSettings: (listener) => {
		return connection.disposableOn("didReceiveSettings", (ev) => {
			if (!settings.useLegacySettingsBehavior && ev.id) return;
			const action = actionStore.getActionById(ev.context);
			if (action) listener(new ActionEvent(action, ev));
		});
	},
	/**
	* Sets the global settings associated the plugin; these settings are only available to this plugin,
	* and should be used to persist information securely.
	* @param settings Settings to save.
	* @example
	* streamDeck.settings.setGlobalSettings({
	*   apiKey,
	*   connectedDate: new Date()
	* })
	*/
	setGlobalSettings: async (settings) => {
		await connection.send({
			event: "setGlobalSettings",
			context: connection.registrationParameters.pluginUUID,
			payload: settings
		});
	}
};
/**
* Validates the current settings behavior is compatible with the Stream Deck version, and the
* minimum version defined within the manifest.
*/
function validateSettingsBehavior() {
	if (!settings.useLegacySettingsBehavior) requiresVersion(7.1, connection.version, "Default onDidReceiveSettings/onDidReceiveGlobalSettings behavior");
}
// node_modules/@elgato/streamdeck/dist/ui.js
/**
* Controller capable of sending/receiving payloads with the property inspector, and listening for events.
*/
var UIController = class {
	/**
	* Action associated with the current property inspector.
	*/
	#action;
	/**
	* To overcome event races, the debounce counter keeps track of appear vs disappear events, ensuring
	* we only clear the current ui when an equal number of matching disappear events occur.
	*/
	#appearanceStackCount = 0;
	/**
	* Initializes a new instance of the {@link UIController} class.
	*/
	constructor() {
		this.onDidAppear((ev) => {
			if (this.#isCurrent(ev.action)) this.#appearanceStackCount++;
			else {
				this.#appearanceStackCount = 1;
				this.#action = ev.action;
			}
		});
		this.onDidDisappear((ev) => {
			if (this.#isCurrent(ev.action)) {
				this.#appearanceStackCount--;
				if (this.#appearanceStackCount <= 0) this.#action = void 0;
			}
		});
	}
	/**
	* Gets the action associated with the current property.
	* @returns The action; otherwise `undefined` when a property inspector is not visible.
	*/
	get action() {
		return this.#action;
	}
	/**
	* Occurs when the property inspector associated with the action becomes visible, i.e. the user
	* selected an action in the Stream Deck application..
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDidAppear(listener) {
		return connection.disposableOn("propertyInspectorDidAppear", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action) listener(new ActionWithoutPayloadEvent(action, ev));
		});
	}
	/**
	* Occurs when the property inspector associated with the action disappears, i.e. the user unselected
	* the action in the Stream Deck application.
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDidDisappear(listener) {
		return connection.disposableOn("propertyInspectorDidDisappear", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action) listener(new ActionWithoutPayloadEvent(action, ev));
		});
	}
	/**
	* Occurs when a message was sent to the plugin _from_ the property inspector.
	* @template TPayload The type of the payload received from the property inspector.
	* @template TSettings The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onSendToPlugin(listener) {
		return connection.disposableOn("sendToPlugin", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action) listener(new SendToPluginEvent(action, ev));
		});
	}
	/**
	* Sends the payload to the property inspector; the payload is only sent when the property inspector
	* is visible for an action provided by this plugin.
	* @param payload Payload to send.
	*/
	async sendToPropertyInspector(payload) {
		if (this.#action) await connection.send({
			event: "sendToPropertyInspector",
			context: this.#action.id,
			payload
		});
	}
	/**
	* Determines whether the specified action is the action for the current property inspector.
	* @param action Action to check against.
	* @returns `true` when the actions are the same.
	*/
	#isCurrent(action) {
		return this.#action?.id === action.id && this.#action?.manifestId === action.manifestId && this.#action?.device?.id === action.device.id;
	}
};
var ui = new UIController();
// node_modules/@elgato/streamdeck/dist/devices/store.js
var __items = /* @__PURE__ */ new Map();
/**
* Provides a read-only store of Stream Deck devices.
*/
var ReadOnlyDeviceStore = class extends Enumerable {
	/**
	* Initializes a new instance of the {@link ReadOnlyDeviceStore}.
	*/
	constructor() {
		super(__items);
	}
	/**
	* Gets the Stream Deck {@link Device} associated with the specified {@link deviceId}.
	* @param deviceId Identifier of the Stream Deck device.
	* @returns The Stream Deck device information; otherwise `undefined` if a device with the {@link deviceId} does not exist.
	*/
	getDeviceById(deviceId) {
		return __items.get(deviceId);
	}
};
/**
* Provides a store of Stream Deck devices.
*/
var DeviceStore = class extends ReadOnlyDeviceStore {
	/**
	* Adds the device to the store.
	* @param device The device.
	*/
	set(device) {
		__items.set(device.id, device);
	}
};
/**
* Singleton instance of the device store.
*/
var deviceStore = new DeviceStore();
// node_modules/@elgato/streamdeck/dist/actions/context.js
/**
* Provides information about an instance of a Stream Deck action.
*/
var ActionContext = class {
	/**
	* Device the action is associated with.
	*/
	#device;
	/**
	* Source of the action.
	*/
	#source;
	/**
	* Initializes a new instance of the {@link ActionContext} class.
	* @param source Source of the action.
	*/
	constructor(source) {
		this.#source = source;
		const device = deviceStore.getDeviceById(source.device);
		if (!device) throw new Error(`Failed to initialize action; device ${source.device} not found`);
		this.#device = device;
	}
	/**
	* Type of the action.
	* - `Keypad` is a key.
	* - `Encoder` is a dial and portion of the touch strip.
	* @returns Controller type.
	*/
	get controllerType() {
		return this.#source.payload.controller;
	}
	/**
	* Stream Deck device the action is positioned on.
	* @returns Stream Deck device.
	*/
	get device() {
		return this.#device;
	}
	/**
	* Action instance identifier.
	* @returns Identifier.
	*/
	get id() {
		return this.#source.context;
	}
	/**
	* Manifest identifier (UUID) for this action type.
	* @returns Manifest identifier.
	*/
	get manifestId() {
		return this.#source.action;
	}
	/**
	* Converts this instance to a serializable object.
	* @returns The serializable object.
	*/
	toJSON() {
		return {
			controllerType: this.controllerType,
			device: this.device,
			id: this.id,
			manifestId: this.manifestId
		};
	}
};
// node_modules/@elgato/streamdeck/dist/actions/action-base.js
var REQUEST_TIMEOUT = 15e3;
/**
* Provides a contextualized instance of an action, allowing for direct communication with the Stream Deck.
* @template TSettings The type of settings associated with the action.
*/
var ActionBase = class extends ActionContext {
	/**
	* Gets the resources (files) associated with this action; these resources are embedded into the action when it is
	* exported, either individually, or as part of a profile.
	*
	* Available from Stream Deck 7.1.
	* @returns The resources.
	*/
	async getResources() {
		requiresVersion(7.1, connection.version, "getResources");
		return (await this.#fetch("getResources", "didReceiveResources")).payload.resources;
	}
	/**
	* Gets the settings associated this action instance.
	* @returns Promise containing the action instance's settings.
	*/
	async getSettings() {
		if (!actionConfig.useLegacySettingsBehavior) {
			const cached = settingsCache.get(this.id);
			if (cached !== void 0) {
				logger.trace(JSON.stringify({
					event: "getSettings",
					context: this.id,
					source: "cache",
					settings: cached
				}));
				return cached;
			}
		}
		return (await this.#fetch("getSettings", "didReceiveSettings")).payload.settings;
	}
	/**
	* Determines whether this instance is a dial.
	* @returns `true` when this instance is a dial; otherwise `false`.
	*/
	isDial() {
		return this.controllerType === "Encoder";
	}
	/**
	* Determines whether this instance is a key.
	* @returns `true` when this instance is a key; otherwise `false`.
	*/
	isKey() {
		return this.controllerType === "Keypad";
	}
	/**
	* Determines whether this instance is an Infobar.
	* @returns `true` when this instance is an Infobar; otherwise `false`.
	*/
	isNeoInfobar() {
		return this.controllerType === "Neo";
	}
	/**
	* Sets the resources (files) associated with this action; these resources are embedded into the action when it is
	* exported, either individually, or as part of a profile.
	*
	* Available from Stream Deck 7.1.
	* @example
	* action.setResources({
	*   fileOne: "c:\\hello-world.txt",
	*   anotherFile: "c:\\icon.png"
	* });
	* @param resources The resources as a map of file paths.
	* @returns `Promise` resolved when the resources are saved to Stream Deck.
	*/
	setResources(resources) {
		requiresVersion(7.1, connection.version, "setResources");
		return connection.send({
			event: "setResources",
			context: this.id,
			payload: resources
		});
	}
	/**
	* Sets the settings associated with this action instance.
	* @param value Settings to persist.
	* @returns `Promise` resolved when the settings are sent to Stream Deck.
	*/
	setSettings(value) {
		settingsCache.delete(this.id);
		return connection.send({
			event: "setSettings",
			context: this.id,
			payload: value
		});
	}
	/**
	* Fetches information from Stream Deck by sending the command, and awaiting the event.
	* @param command Name of the event (command) to send.
	* @param event Name of the event to await.
	* @returns The payload from the received event.
	*/
	async #fetch(command, event) {
		const { resolve, reject, promise } = withResolvers();
		const timeoutId = setTimeout(() => {
			listener.dispose();
			reject("The request timed out");
		}, REQUEST_TIMEOUT);
		const listener = connection.disposableOn(event, (ev) => {
			if (ev.context == this.id) {
				clearTimeout(timeoutId);
				listener.dispose();
				resolve(ev);
			}
		});
		await connection.send({
			event: command,
			context: this.id,
			id: randomUUID()
		});
		return promise;
	}
};
// node_modules/@elgato/streamdeck/dist/actions/dial.js
/**
* Provides a contextualized instance of a dial action.
* @template TSettings The type of settings associated with the action.
*/
var DialAction = class extends ActionBase {
	/**
	* Private backing field for the coordinates.
	*/
	#coordinates;
	/**
	* Initializes a new instance of the {@see DialAction} class.
	* @param source Source of the action.
	*/
	constructor(source) {
		super(source);
		if (source.payload.controller !== "Encoder") throw new Error("Unable to create DialAction; source event is not a Encoder");
		this.#coordinates = Object.freeze(source.payload.coordinates);
	}
	/**
	* Coordinates of the dial.
	* @returns The coordinates.
	*/
	get coordinates() {
		return this.#coordinates;
	}
	/**
	* Sets the feedback for the current layout associated with this action instance, allowing for the visual items to be updated. Layouts are a powerful way to provide dynamic information
	* to users, and can be assigned in the manifest, or dynamically via {@link DialAction.setFeedbackLayout}.
	*
	* The {@link feedback} payload defines which items within the layout will be updated, and are identified by their property name (defined as the `key` in the layout's definition).
	* The values can either by a complete new definition, a `string` for layout item types of `text` and `pixmap`, or a `number` for layout item types of `bar` and `gbar`.
	* @param feedback Object containing information about the layout items to be updated.
	* @returns `Promise` resolved when the request to set the {@link feedback} has been sent to Stream Deck.
	*/
	setFeedback(feedback) {
		return connection.send({
			event: "setFeedback",
			context: this.id,
			payload: feedback
		});
	}
	/**
	* Sets the layout associated with this action instance. The layout must be either a built-in layout identifier, or path to a local layout JSON file within the plugin's folder.
	* Use in conjunction with {@link DialAction.setFeedback} to update the layout's current items' settings.
	* @param layout Name of a pre-defined layout, or relative path to a custom one.
	* @returns `Promise` resolved when the new layout has been sent to Stream Deck.
	*/
	setFeedbackLayout(layout) {
		return connection.send({
			event: "setFeedbackLayout",
			context: this.id,
			payload: { layout }
		});
	}
	/**
	* Sets the {@link image} to be display for this action instance within Stream Deck app.
	*
	* NB: The image can only be set by the plugin when the the user has not specified a custom image.
	* @param image Image to display; this can be either a path to a local file within the plugin's folder, a base64 encoded `string` with the mime type declared (e.g. PNG, JPEG, etc.),
	* or an SVG `string`. When `undefined`, the image from the manifest will be used.
	* @returns `Promise` resolved when the request to set the {@link image} has been sent to Stream Deck.
	*/
	setImage(image) {
		return connection.send({
			event: "setImage",
			context: this.id,
			payload: { image }
		});
	}
	/**
	* Sets the {@link title} displayed for this action instance.
	*
	* NB: The title can only be set by the plugin when the the user has not specified a custom title.
	* @param title Title to display.
	* @returns `Promise` resolved when the request to set the {@link title} has been sent to Stream Deck.
	*/
	setTitle(title) {
		return this.setFeedback({ title });
	}
	/**
	* Sets the trigger (interaction) {@link descriptions} associated with this action instance. Descriptions are shown within the Stream Deck application, and informs the user what
	* will happen when they interact with the action, e.g. rotate, touch, etc. When {@link descriptions} is `undefined`, the descriptions will be reset to the values provided as part
	* of the manifest.
	*
	* NB: Applies to encoders (dials / touchscreens) found on Stream Deck + devices.
	* @param descriptions Descriptions that detail the action's interaction.
	* @returns `Promise` resolved when the request to set the {@link descriptions} has been sent to Stream Deck.
	*/
	setTriggerDescription(descriptions) {
		return connection.send({
			event: "setTriggerDescription",
			context: this.id,
			payload: descriptions || {}
		});
	}
	/**
	* Shows a temporary alert (i.e. warning) indicator on the touch strip associated with the action.
	* @returns `Promise` resolved when the request to show an alert has been sent to Stream Deck.
	*/
	showAlert() {
		return connection.send({
			event: "showAlert",
			context: this.id
		});
	}
	/**
	* @inheritdoc
	*/
	toJSON() {
		return {
			...super.toJSON(),
			coordinates: this.coordinates
		};
	}
};
// node_modules/@elgato/streamdeck/dist/actions/key.js
/**
* Provides a contextualized instance of a key action.
* @template TSettings The type of settings associated with the action.
*/
var KeyAction = class extends ActionBase {
	/**
	* Private backing field for the coordinates.
	*/
	#coordinates;
	/**
	* Source of the action.
	*/
	#source;
	/**
	* Initializes a new instance of the {@see KeyAction} class.
	* @param source Source of the action.
	*/
	constructor(source) {
		super(source);
		if (source.payload.controller !== "Keypad") throw new Error("Unable to create KeyAction; source event is not a Keypad");
		this.#coordinates = !source.payload.isInMultiAction ? Object.freeze(source.payload.coordinates) : void 0;
		this.#source = source;
	}
	/**
	* Coordinates of the key; otherwise `undefined` when the action is part of a multi-action.
	* @returns The coordinates.
	*/
	get coordinates() {
		return this.#coordinates;
	}
	/**
	* Determines whether the key is part of a multi-action.
	* @returns `true` when in a multi-action; otherwise `false`.
	*/
	isInMultiAction() {
		return this.#source.payload.isInMultiAction;
	}
	/**
	* Sets the {@link image} to be display for this action instance.
	*
	* NB: The image can only be set by the plugin when the the user has not specified a custom image.
	* @param image Image to display; this can be either a path to a local file within the plugin's folder, a base64 encoded `string` with the mime type declared (e.g. PNG, JPEG, etc.),
	* or an SVG `string`. When `undefined`, the image from the manifest will be used.
	* @param options Additional options that define where and how the image should be rendered.
	* @returns `Promise` resolved when the request to set the {@link image} has been sent to Stream Deck.
	*/
	setImage(image, options) {
		return connection.send({
			event: "setImage",
			context: this.id,
			payload: {
				image,
				...options
			}
		});
	}
	/**
	* Sets the current {@link state} of this action instance; only applies to actions that have multiple states defined within the manifest.
	* @param state State to set; this be either 0, or 1.
	* @returns `Promise` resolved when the request to set the state of an action instance has been sent to Stream Deck.
	*/
	setState(state) {
		return connection.send({
			event: "setState",
			context: this.id,
			payload: { state }
		});
	}
	/**
	* Sets the {@link title} displayed for this action instance.
	*
	* NB: The title can only be set by the plugin when the the user has not specified a custom title.
	* @param title Title to display; when `undefined` the title within the manifest will be used.
	* @param options Additional options that define where and how the title should be rendered.
	* @returns `Promise` resolved when the request to set the {@link title} has been sent to Stream Deck.
	*/
	setTitle(title, options) {
		return connection.send({
			event: "setTitle",
			context: this.id,
			payload: {
				title,
				...options
			}
		});
	}
	/**
	* Shows a temporary alert (i.e. warning), in the form of an exclamation mark in a yellow triangle, on the key.
	* @returns `Promise` resolved when the request to show an alert has been sent to Stream Deck.
	*/
	showAlert() {
		return connection.send({
			event: "showAlert",
			context: this.id
		});
	}
	/**
	* Temporarily shows an "OK" (i.e. success), in the form of a check-mark in a green circle, on this action instance.
	* Used to provide visual feedback when an action successfully
	* executed.
	* @returns `Promise` resolved when the request to show an "OK" has been sent to Stream Deck.
	*/
	showOk() {
		return connection.send({
			event: "showOk",
			context: this.id
		});
	}
	/**
	* @inheritdoc
	*/
	toJSON() {
		return {
			...super.toJSON(),
			coordinates: this.coordinates,
			isInMultiAction: this.isInMultiAction()
		};
	}
};
// node_modules/@elgato/streamdeck/dist/actions/neo-infobar.js
/**
* Provides a contextualized instance of a Neo Infobar action found on Stream Deck Neo.
* @template TSettings The type of settings associated with the action.
*/
var NeoInfobarAction = class extends ActionBase {
	/**
	* Private backing field for the coordinates.
	*/
	#coordinates;
	/**
	* Initializes a new instance of the {@see NeoInfobarAction} class.
	* @param source Source of the action.
	*/
	constructor(source) {
		super(source);
		if (source.payload.controller !== "Neo") throw new Error("Unable to create NeoInfobarAction; source event controller is not 'Neo'");
		this.#coordinates = Object.freeze(source.payload.coordinates);
	}
	/**
	* Coordinates of the Infobar.
	* @returns The coordinates.
	*/
	get coordinates() {
		return this.#coordinates;
	}
	/**
	* Sets the feedback for the current layout associated with this action instance, allowing for the visual items to be
	* updated. Layouts are a powerful way to provide dynamic information to users, and can be assigned in the manifest,
	* or dynamically via `setFeedbackLayout`.
	*
	* The `feedback` payload defines which items within the layout will be updated, and are identified by their property
	* name (defined as the `key` in the layout's definition). The values can either be a complete new definition, a `string`
	* for layout item types of `text` and `pixmap`, or a `number` for layout item types of `bar` and `gbar`.
	* @param feedback Object containing information about the layout items to be updated.
	* @returns `Promise` resolved when the request to set the `feedback` has been sent to Stream Deck.
	*/
	setFeedback(feedback) {
		return connection.send({
			event: "setFeedback",
			context: this.id,
			payload: feedback
		});
	}
	/**
	* Sets the layout associated with this action instance. The layout must be a path to a local layout JSON file within
	* the plugin's folder. Use in conjunction with `setFeedback` to update the layout's current items' settings.
	* @param layout Relative path to the layout file.
	* @returns `Promise` resolved when the new layout has been sent to Stream Deck.
	*/
	setFeedbackLayout(layout) {
		return connection.send({
			event: "setFeedbackLayout",
			context: this.id,
			payload: { layout }
		});
	}
	/**
	* @inheritdoc
	*/
	toJSON() {
		return {
			...super.toJSON(),
			coordinates: this.coordinates
		};
	}
};
// node_modules/@elgato/streamdeck/dist/actions/service.js
var manifest = new Lazy(() => getManifest());
/**
* Provides functions, and information, for interacting with Stream Deck actions.
*/
var ActionService = class extends ReadOnlyActionStore {
	/**
	* Initializes a new instance of the {@link ActionService} class.
	*/
	constructor() {
		super();
		connection.prependListener("willAppear", (ev) => {
			const action = this.#createAction(ev);
			actionStore.set(action);
			if (!actionConfig.useLegacySettingsBehavior) settingsCache.set(ev.context, ev.payload.settings);
		});
		connection.prependListener("didReceiveSettings", (ev) => {
			if (!actionConfig.useLegacySettingsBehavior) settingsCache.set(ev.context, ev.payload.settings);
		});
		connection.prependListener("willDisappear", (ev) => {
			actionStore.delete(ev.context);
			settingsCache.delete(ev.context);
		});
	}
	/**
	* Occurs when the user presses a dial (Stream Deck +).
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDialDown(listener) {
		return connection.disposableOn("dialDown", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action?.isDial()) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when the user rotates a dial (Stream Deck +).
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDialRotate(listener) {
		return connection.disposableOn("dialRotate", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action?.isDial()) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when the user releases a pressed dial (Stream Deck +).
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDialUp(listener) {
		return connection.disposableOn("dialUp", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action?.isDial()) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when the resources are updated within the property inspector.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDidReceiveResources(listener) {
		return connection.disposableOn("didReceiveResources", (ev) => {
			if (ev.id !== void 0) return;
			const action = actionStore.getActionById(ev.context);
			if (action) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when the user presses a action down.
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onKeyDown(listener) {
		return connection.disposableOn("keyDown", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action?.isKey()) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when the user releases a pressed action.
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onKeyUp(listener) {
		return connection.disposableOn("keyUp", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action?.isKey()) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when the user updates an action's title settings in the Stream Deck application.
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onTitleParametersDidChange(listener) {
		return connection.disposableOn("titleParametersDidChange", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when the user taps the touchscreen (Stream Deck +).
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onTouchTap(listener) {
		return connection.disposableOn("touchTap", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action?.isDial()) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when an action appears on the Stream Deck due to the user navigating to another page, profile, folder, etc. This also occurs during startup if the action is on the "front
	* page". An action refers to _all_ types of actions, e.g. keys, dials,
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onWillAppear(listener) {
		return connection.disposableOn("willAppear", (ev) => {
			const action = actionStore.getActionById(ev.context);
			if (action) listener(new ActionEvent(action, ev));
		});
	}
	/**
	* Occurs when an action disappears from the Stream Deck due to the user navigating to another page, profile, folder, etc. An action refers to _all_ types of actions, e.g. keys,
	* dials, touchscreens, pedals, etc.
	* @template T The type of settings associated with the action.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onWillDisappear(listener) {
		return connection.disposableOn("willDisappear", (ev) => listener(new ActionEvent(new ActionContext(ev), ev)));
	}
	/**
	* Registers the action with the Stream Deck, routing all events associated with the {@link SingletonAction.manifestId} to the specified {@link action}.
	* @param action The action to register.
	* @example
	* ＠action({ UUID: "com.elgato.test.action" })
	* class MyCustomAction extends SingletonAction {
	*     export function onKeyDown(ev: KeyDownEvent) {
	*         // Do some awesome thing.
	*     }
	* }
	*
	* streamDeck.actions.registerAction(new MyCustomAction());
	*/
	registerAction(action) {
		if (action.manifestId === void 0) throw new Error("The action's manifestId cannot be undefined.");
		if (manifest.value !== null && !manifest.value.Actions.some((a) => a.UUID === action.manifestId)) throw new Error(`The action's manifestId was not found within the manifest: ${action.manifestId}`);
		const { manifestId } = action;
		const route = (fn, listener) => {
			const boundedListener = listener?.bind(action);
			if (boundedListener === void 0) return;
			fn.bind(action)(async (ev) => {
				if (ev.action.manifestId == manifestId) await boundedListener(ev);
			});
		};
		route(this.onDialDown, action.onDialDown);
		route(this.onDialUp, action.onDialUp);
		route(this.onDialRotate, action.onDialRotate);
		route(ui.onSendToPlugin, action.onSendToPlugin);
		route(this.onDidReceiveResources, action.onDidReceiveResources);
		route(settings.onDidReceiveSettings, action.onDidReceiveSettings);
		route(this.onKeyDown, action.onKeyDown);
		route(this.onKeyUp, action.onKeyUp);
		route(ui.onDidAppear, action.onPropertyInspectorDidAppear);
		route(ui.onDidDisappear, action.onPropertyInspectorDidDisappear);
		route(this.onTitleParametersDidChange, action.onTitleParametersDidChange);
		route(this.onTouchTap, action.onTouchTap);
		route(this.onWillAppear, action.onWillAppear);
		route(this.onWillDisappear, action.onWillDisappear);
	}
	/**
	* Creates an instance of an action from its associated controller.
	* @param ev Event that contains the controller.
	* @returns The action instance.
	*/
	#createAction(ev) {
		switch (ev.payload.controller) {
			case "Encoder": return new DialAction(ev);
			case "Neo": return new NeoInfobarAction(ev);
			default: return new KeyAction(ev);
		}
	}
};
/**
* Service for interacting with Stream Deck actions.
*/
var actionService = new ActionService();
// node_modules/@elgato/streamdeck/dist/devices/device.js
/**
* Provides information about a device.
*/
var Device = class {
	/**
	* Private backing field for {@link Device.isConnected}.
	*/
	#isConnected = false;
	/**
	* Private backing field for the device's information.
	*/
	#info;
	/**
	* Unique identifier of the device.
	*/
	id;
	/**
	* Initializes a new instance of the {@link Device} class.
	* @param id Device identifier.
	* @param info Information about the device.
	* @param isConnected Determines whether the device is connected.
	*/
	constructor(id, info, isConnected) {
		this.id = id;
		this.#info = info;
		this.#isConnected = isConnected;
		connection.prependListener("deviceDidConnect", (ev) => {
			if (ev.device === this.id) {
				this.#info = ev.deviceInfo;
				this.#isConnected = true;
			}
		});
		connection.prependListener("deviceDidChange", (ev) => {
			if (ev.device === this.id) this.#info = ev.deviceInfo;
		});
		connection.prependListener("deviceDidDisconnect", (ev) => {
			if (ev.device === this.id) this.#isConnected = false;
		});
	}
	/**
	* Actions currently visible on the device.
	* @returns Collection of visible actions.
	*/
	get actions() {
		return actionStore.filter((a) => a.device.id === this.id);
	}
	/**
	* Determines whether the device is currently connected.
	* @returns `true` when the device is connected; otherwise `false`.
	*/
	get isConnected() {
		return this.#isConnected;
	}
	/**
	* Name of the device, as specified by the user in the Stream Deck application.
	* @returns Name of the device.
	*/
	get name() {
		return this.#info.name;
	}
	/**
	* Number of action slots, excluding dials / touchscreens, available to the device.
	* @returns Size of the device.
	*/
	get size() {
		return this.#info.size;
	}
	/**
	* Type of the device that was connected, e.g. Stream Deck +, Stream Deck Pedal, etc. See {@link DeviceType}.
	* @returns Type of the device.
	*/
	get type() {
		return this.#info.type;
	}
};
// node_modules/@elgato/streamdeck/dist/devices/service.js
/**
* Provides functions, and information, for interacting with Stream Deck actions.
*/
var DeviceService = class extends ReadOnlyDeviceStore {
	/**
	* Initializes a new instance of the {@link DeviceService}.
	*/
	constructor() {
		super();
		connection.once("connected", (info) => {
			info.devices.forEach((dev) => deviceStore.set(new Device(dev.id, dev, false)));
		});
		connection.on("deviceDidConnect", ({ device: id, deviceInfo }) => {
			if (!deviceStore.getDeviceById(id)) deviceStore.set(new Device(id, deviceInfo, true));
		});
		connection.on("deviceDidChange", ({ device: id, deviceInfo }) => {
			if (!deviceStore.getDeviceById(id)) deviceStore.set(new Device(id, deviceInfo, false));
		});
	}
	/**
	* Occurs when a Stream Deck device changed, for example its name or size.
	*
	* Available from Stream Deck 7.0.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDeviceDidChange(listener) {
		requiresVersion(7, connection.version, "onDeviceDidChange");
		return connection.disposableOn("deviceDidChange", (ev) => listener(new DeviceEvent(ev, this.getDeviceById(ev.device))));
	}
	/**
	* Occurs when a Stream Deck device is connected. See also {@link DeviceService.onDeviceDidConnect}.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDeviceDidConnect(listener) {
		return connection.disposableOn("deviceDidConnect", (ev) => listener(new DeviceEvent(ev, this.getDeviceById(ev.device))));
	}
	/**
	* Occurs when a Stream Deck device is disconnected. See also {@link DeviceService.onDeviceDidDisconnect}.
	* @param listener Function to be invoked when the event occurs.
	* @returns A disposable that, when disposed, removes the listener.
	*/
	onDeviceDidDisconnect(listener) {
		return connection.disposableOn("deviceDidDisconnect", (ev) => listener(new DeviceEvent(ev, this.getDeviceById(ev.device))));
	}
};
/**
* Provides functions, and information, for interacting with Stream Deck actions.
*/
var deviceService = new DeviceService();
// node_modules/@elgato/streamdeck/dist/i18n.js
/**
* Loads a locale from the file system.
* @param language Language to load.
* @returns Contents of the locale.
*/
function fileSystemLocaleProvider(language) {
	const filePath = path.join(process.cwd(), `${language}.json`);
	if (!fs.existsSync(filePath)) return null;
	try {
		return parseLocalizations(fs.readFileSync(filePath, { flag: "r" })?.toString());
	} catch (err) {
		logger.error(`Failed to load translations from ${filePath}`, err);
		return null;
	}
}
/**
* Parses the localizations from the specified contents, or throws a `TypeError` when unsuccessful.
* @param contents Contents that represent the stringified JSON containing the localizations.
* @returns The localizations; otherwise a `TypeError`.
*/
function parseLocalizations(contents) {
	const json = JSON.parse(contents);
	if (json !== void 0 && json !== null && typeof json === "object" && "Localization" in json) return json["Localization"];
	throw new TypeError(`Translations must be a JSON object nested under a property named "Localization"`);
}
// node_modules/@elgato/streamdeck/dist/profiles.js
var profiles_exports = /* @__PURE__ */ __exportAll({ switchToProfile: () => switchToProfile });
/**
* Requests the Stream Deck switches the current profile of the specified {@link deviceId} to the {@link profile}; when no {@link profile} is provided the previously active profile
* is activated.
*
* NB: Plugins may only switch to profiles distributed with the plugin, as defined within the manifest, and cannot access user-defined profiles.
* @param deviceId Unique identifier of the device where the profile should be set.
* @param profile Optional name of the profile to switch to; when `undefined` the previous profile will be activated. Name must be identical to the one provided in the manifest.
* @param page Optional page to show when switching to the {@link profile}, indexed from 0. When `undefined`, the page that was previously visible (when switching away from the
* profile) will be made visible.
* @returns `Promise` resolved when the request to switch the `profile` has been sent to Stream Deck.
*/
function switchToProfile(deviceId, profile, page) {
	if (page !== void 0) requiresVersion(6.5, connection.version, "Switching to a profile page");
	return connection.send({
		event: "switchToProfile",
		context: connection.registrationParameters.pluginUUID,
		device: deviceId,
		payload: {
			page,
			profile
		}
	});
}
// node_modules/@elgato/streamdeck/dist/system.js
var system_exports = /* @__PURE__ */ __exportAll({
	onApplicationDidLaunch: () => onApplicationDidLaunch,
	onApplicationDidTerminate: () => onApplicationDidTerminate,
	onDidReceiveDeepLink: () => onDidReceiveDeepLink,
	onSystemDidWakeUp: () => onSystemDidWakeUp,
	openUrl: () => openUrl
});
/**
* Occurs when a monitored application is launched. Monitored applications can be defined in the manifest via the {@link Manifest.ApplicationsToMonitor} property.
* See also {@link onApplicationDidTerminate}.
* @param listener Function to be invoked when the event occurs.
* @returns A disposable that, when disposed, removes the listener.
*/
function onApplicationDidLaunch(listener) {
	return connection.disposableOn("applicationDidLaunch", (ev) => listener(new ApplicationEvent(ev)));
}
/**
* Occurs when a monitored application terminates. Monitored applications can be defined in the manifest via the {@link Manifest.ApplicationsToMonitor} property.
* See also {@link onApplicationDidLaunch}.
* @param listener Function to be invoked when the event occurs.
* @returns A disposable that, when disposed, removes the listener.
*/
function onApplicationDidTerminate(listener) {
	return connection.disposableOn("applicationDidTerminate", (ev) => listener(new ApplicationEvent(ev)));
}
/**
* Occurs when a deep-link message is routed to the plugin from Stream Deck. One-way deep-link messages can be sent to plugins from external applications using the URL format
* `streamdeck://plugins/message/<PLUGIN_UUID>/{MESSAGE}`.
* @param listener Function to be invoked when the event occurs.
* @returns A disposable that, when disposed, removes the listener.
*/
function onDidReceiveDeepLink(listener) {
	requiresVersion(6.5, connection.version, "Receiving deep-link messages");
	return connection.disposableOn("didReceiveDeepLink", (ev) => listener(new DidReceiveDeepLinkEvent(ev)));
}
/**
* Occurs when the computer wakes up.
* @param listener Function to be invoked when the event occurs.
* @returns A disposable that, when disposed, removes the listener.
*/
function onSystemDidWakeUp(listener) {
	return connection.disposableOn("systemDidWakeUp", (ev) => listener(new Event(ev)));
}
/**
* Opens the specified `url` in the user's default browser.
* @param url URL to open.
* @returns `Promise` resolved when the request to open the `url` has been sent to Stream Deck.
*/
function openUrl(url) {
	return connection.send({
		event: "openUrl",
		payload: { url }
	});
}
// node_modules/@elgato/streamdeck/dist/actions/singleton-action.js
/**
* Provides the main bridge between the plugin and the Stream Deck allowing the plugin to send requests and receive events, e.g. when the user presses an action.
* @template T The type of settings associated with the action.
*/
var SingletonAction = class {
	/**
	* The universally-unique value that identifies the action within the manifest.
	*/
	manifestId;
	/**
	* Gets the visible actions with the `manifestId` that match this instance's.
	* @returns The visible actions.
	*/
	get actions() {
		return actionStore.filter((a) => a.manifestId === this.manifestId);
	}
};
// node_modules/@elgato/streamdeck/dist/index.js
var i18n;
var streamDeck = {
	/**
	* Namespace for event listeners and functionality relating to Stream Deck actions.
	* @returns Actions namespace.
	*/
	get actions() {
		return actionService;
	},
	/**
	* Namespace for interacting with Stream Deck devices.
	* @returns Devices namespace.
	*/
	get devices() {
		return deviceService;
	},
	/**
	* Internalization provider, responsible for managing localizations and translating resources.
	* @returns Internalization provider.
	*/
	get i18n() {
		return i18n ??= new I18nProvider(this.info.application.language, fileSystemLocaleProvider);
	},
	/**
	* Registration and application information provided by Stream Deck during initialization.
	* @returns Registration information.
	*/
	get info() {
		return connection.registrationParameters.info;
	},
	/**
	* Logger responsible for capturing log messages.
	* @returns The logger.
	*/
	get logger() {
		return logger;
	},
	/**
	* Namespace for Stream Deck profiles.
	* @returns Profiles namespace.
	*/
	get profiles() {
		return profiles_exports;
	},
	/**
	* Namespace for persisting settings within Stream Deck.
	* @returns Settings namespace.
	*/
	get settings() {
		return settings;
	},
	/**
	* Namespace for interacting with, and receiving events from, the system the plugin is running on.
	* @returns System namespace.
	*/
	get system() {
		return system_exports;
	},
	/**
	* Namespace for interacting with UI (property inspector) associated with the plugin.
	* @returns UI namespace.
	*/
	get ui() {
		return ui;
	},
	/**
	* Connects the plugin to the Stream Deck.
	*/
	async connect() {
		validateSettingsBehavior();
		await connection.connect();
	}
};
// streamdeck/src/draw.js
var BG = "#0e0f12";
var TEXT = "#f4f4f5";
var DIM = "#a1a1aa";
var RED = "#ef4444";
var VIOLET = "#7c3aed";
var ROSE = "#f43f5e";
var ICONS = {
	golive: "<circle cx=\"24\" cy=\"24\" r=\"5.5\" fill=\"currentColor\"/><path d=\"M14.5 14.5a13.4 13.4 0 0 0 0 19M33.5 14.5a13.4 13.4 0 0 1 0 19M8 8a22.6 22.6 0 0 0 0 32M40 8a22.6 22.6 0 0 1 0 32\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"4\" stroke-linecap=\"round\"/>",
	record: "<circle cx=\"24\" cy=\"24\" r=\"19\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"4\"/><circle cx=\"24\" cy=\"24\" r=\"10\" fill=\"currentColor\"/>",
	scene: "<rect x=\"5\" y=\"9\" width=\"38\" height=\"26\" rx=\"4\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"4\"/><path d=\"M16 42h16\" stroke=\"currentColor\" stroke-width=\"4\" stroke-linecap=\"round\"/>",
	workflow: "<path d=\"M27 4 9 27h13l-2 17 19-25H26z\" fill=\"currentColor\"/>",
	mic: "<rect x=\"17\" y=\"4\" width=\"14\" height=\"25\" rx=\"7\" fill=\"currentColor\"/><path d=\"M9 22a15 15 0 0 0 30 0M24 37v7\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"4\" stroke-linecap=\"round\"/>",
	replay: "<path d=\"M10 25a15 15 0 1 0 5-11\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"4\" stroke-linecap=\"round\"/><path d=\"M17 5v11H6\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
	variable: "<path d=\"M19 6 13 42M35 6l-6 36M8 17h34M6 31h34\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"4\" stroke-linecap=\"round\"/>",
	heart: "<path d=\"M24 43C10 33 4 25 4 16.500A10.800 10.800 0 0 1 24 11a10.800 10.800 0 0 1 20 5.500C44 25 38 33 24 43z\" fill=\"currentColor\"/>"
};
var esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({
	"&": "&amp;",
	"<": "&lt;",
	">": "&gt;",
	"\"": "&quot;",
	"'": "&#39;"
})[c]);
/** Splits a label over at most two lines of about `max` characters. */
function wrap(text, max = 11) {
	const words = String(text ?? "").trim().split(/\s+/).filter(Boolean);
	const lines = [""];
	for (const w of words) {
		const next = lines.at(-1) ? `${lines.at(-1)} ${w}` : w;
		if (next.length <= max || !lines.at(-1)) lines[lines.length - 1] = next;
		else if (lines.length < 2) lines.push(w);
		else lines[1] = `${lines[1]} ${w}`;
	}
	return lines.map((l) => l.length > max + 1 ? `${l.slice(0, max)}…` : l).filter(Boolean);
}
var label = (text, color, y = 122) => {
	const lines = wrap(text);
	const top = lines.length > 1 ? y - 20 : y;
	return lines.map((l, i) => `<text x="72" y="${top + i * 22}" font-size="20" font-weight="600" fill="${color}">${esc(l)}</text>`).join("");
};
/**
* One key. `icon` with a `text` below, or a big `value` with a `text` below.
* `on`: lit background. `slash`: crossed-out icon.
*/
function key({ icon, value, text = "", on = null, color = TEXT, slash = false, dim = false }) {
	const bg = on ?? BG;
	const fg = dim ? DIM : color;
	const two = wrap(text).length > 1;
	let body = "";
	if (value !== void 0) {
		const v = String(value);
		const size = v.length <= 2 ? 72 : v.length === 3 ? 58 : v.length <= 5 ? 40 : v.length <= 8 ? 26 : 19;
		const shown = v.length > 12 ? `${v.slice(0, 11)}…` : v;
		body = `<text x="72" y="${(two ? 52 : 60) + size * .36}" font-size="${size}" font-weight="700" fill="${fg}">${esc(shown)}</text>`;
	} else if (icon) {
		const s = two ? 1.15 : 1.35;
		const [x, y] = [72 - 24 * s, (two ? 44 : 54) - 24 * s];
		body = `<g transform="translate(${x} ${y}) scale(${s})" color="${fg}">${ICONS[icon]}${slash ? `<path d="M6 6l36 36" stroke="${bg}" stroke-width="10"/><path d="M6 6l36 36" stroke="currentColor" stroke-width="4" stroke-linecap="round"/>` : ""}</g>`;
	}
	return `<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" fill="${bg}"/><g font-family="Inter, 'Segoe UI', 'Helvetica Neue', Arial, sans-serif" text-anchor="middle">${body}${label(text, dim ? DIM : TEXT)}</g></svg>`;
}
/** 1:02:03, or 12:34 under an hour. */
function clock(ms) {
	const s = Math.max(0, Math.floor(ms / 1e3));
	const two = (n) => String(n).padStart(2, "0");
	const h = Math.floor(s / 3600);
	return h ? `${h}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${two(Math.floor(s / 60))}:${two(s % 60)}`;
}
/** What a key shows for its settings and the current state. */
function face(kind, settings, link, now = Date.now()) {
	const s = settings ?? {};
	const st = link.state;
	const icon = {
		golive: "golive",
		record: "record",
		scene: "scene",
		workflow: "workflow",
		mute: "mic",
		variable: "variable",
		replay: "replay",
		heartrate: "heart"
	}[kind];
	const own = (d) => s.label?.trim() || d;
	if (link.status === "pairing") return key({
		value: link.code,
		text: "Allow in Rogue Studio",
		color: "#c4b5fd"
	});
	if (link.status === "denied") return key({
		icon,
		text: "Press to ask again",
		dim: true
	});
	if (link.status === "update") return key({
		icon,
		text: "Update this plugin",
		dim: true
	});
	if (link.status !== "ready" || !st) return key({
		icon,
		text: own("Open Rogue Studio"),
		dim: true
	});
	switch (kind) {
		case "golive": return st.live ? key({
			icon,
			on: RED,
			text: own(clock(now - (st.liveSince ?? now)))
		}) : key({
			icon,
			text: own("Go Live")
		});
		case "record": return st.recording ? key({
			icon,
			on: "#7f1d1d",
			text: own(clock(now - (st.recordingSince ?? now)))
		}) : key({
			icon,
			text: own("Record")
		});
		case "scene": {
			const c = st.scenes.find((x) => x.id === s.sceneId);
			if (!c) return key({
				icon,
				text: s.sceneId ? "Scene is gone" : "Choose a scene",
				dim: true
			});
			return key({
				icon,
				on: st.scene === c.id ? VIOLET : null,
				text: own(c.name)
			});
		}
		case "workflow": {
			const w = st.workflows.find((x) => x.id === s.workflowId);
			if (!w) return key({
				icon,
				text: s.workflowId ? "Workflow is gone" : "Choose a workflow",
				dim: true
			});
			return key({
				icon,
				color: "#c4b5fd",
				text: own(w.name)
			});
		}
		case "mute": {
			const src = st.sources.find((x) => x.ids.includes(s.sourceId));
			if (!src) return key({
				icon,
				text: s.sourceId ? "Source is gone" : "Choose a source",
				dim: true
			});
			return key({
				icon,
				slash: src.muted,
				on: src.muted ? RED : null,
				text: own(src.name)
			});
		}
		case "variable": {
			const name = s.name?.trim();
			if (!name) return key({
				icon,
				text: "Choose a variable",
				dim: true
			});
			return key({
				value: st.vars[name] ?? "0",
				text: own(name)
			});
		}
		case "heartrate": return st.heartRate == null ? key({
			icon,
			text: own("No heart rate"),
			dim: true
		}) : key({
			value: st.heartRate,
			color: ROSE,
			text: own("bpm")
		});
		default: return key({
			icon,
			text: own("Save replay")
		});
	}
}
var FIRST_PORT = 7470;
var PORTS = 20;
var Link = class {
	status = "closed";
	code = "";
	state = null;
	#ws = null;
	#port = null;
	#waiting = /* @__PURE__ */ new Map();
	#seq = 0;
	#timer = null;
	#stopped = false;
	/**
	* @param {{ load(): Promise<object>, save(v: object): Promise<void>, onChange(): void, log(m: string): void, ports?: number[], retryMs?: number }} o
	*/
	constructor(o) {
		this.o = o;
		this.ports = o.ports ?? Array.from({ length: PORTS }, (_, i) => FIRST_PORT + i);
	}
	async start() {
		this.settings = await this.o.load() ?? {};
		if (!this.settings.clientId) {
			this.settings = {
				...this.settings,
				clientId: randomUUID()
			};
			await this.o.save(this.settings);
		}
		this.#connect();
	}
	stop() {
		this.#stopped = true;
		clearTimeout(this.#timer);
		this.#ws?.terminate();
	}
	/** After "Not allowed": ask again (a key was pressed). */
	retry() {
		if (this.status === "ready" || this.status === "pairing") return;
		clearTimeout(this.#timer);
		if (!this.#ws) this.#connect();
	}
	#set(status, code = "") {
		if (this.status === status && this.code === code) return;
		this.status = status;
		this.code = code;
		this.o.onChange();
	}
	#open(port) {
		return new Promise((ok) => {
			const ws = new wrapper_default(`ws://127.0.0.1:${port}/streamdeck`, {
				handshakeTimeout: 1500,
				maxPayload: 1 << 20
			});
			ws.once("open", () => ok(ws));
			ws.once("error", () => ok(null));
		});
	}
	async #connect() {
		const order = this.#port ? [this.#port, ...this.ports.filter((p) => p !== this.#port)] : this.ports;
		let ws = null;
		for (const p of order) {
			if (this.#stopped) return;
			ws = await this.#open(p);
			if (ws) {
				this.#port = p;
				break;
			}
		}
		if (!ws) return this.#later();
		this.#ws = ws;
		let alive = true;
		const beat = setInterval(() => {
			if (!alive) return ws.terminate();
			alive = false;
			ws.ping();
		}, 15e3);
		ws.on("pong", () => alive = true);
		ws.on("message", (data) => {
			alive = true;
			let m;
			try {
				m = JSON.parse(data.toString());
			} catch {
				return;
			}
			this.#message(m);
		});
		ws.on("error", () => {});
		ws.on("close", () => {
			clearInterval(beat);
			this.#ws = null;
			this.state = null;
			for (const f of this.#waiting.values()) f({
				ok: false,
				error: "Rogue Studio closed."
			});
			this.#waiting.clear();
			if (this.#stopped) return;
			if (this.status === "denied" || this.status === "update") return;
			this.#set("closed");
			this.#later();
		});
		ws.send(JSON.stringify({
			type: "hello",
			protocol: 1,
			id: this.settings.clientId,
			name: this.o.name ?? "Stream Deck",
			token: this.settings.token
		}));
	}
	#later() {
		if (this.#stopped) return;
		clearTimeout(this.#timer);
		this.#timer = setTimeout(() => void this.#connect(), this.o.retryMs ?? 3e3);
	}
	async #message(m) {
		switch (m.type) {
			case "pairing": return this.#set("pairing", m.code);
			case "paired":
				this.settings = {
					...this.settings,
					token: m.token
				};
				return this.o.save(this.settings);
			case "denied": return this.#set("denied");
			case "removed":
				this.settings = {
					...this.settings,
					token: void 0
				};
				await this.o.save(this.settings);
				return this.#set("denied");
			case "update":
				this.o.log(m.message);
				return this.#set("update");
			case "state":
				this.state = m;
				this.status = "ready";
				return this.o.onChange();
			case "done":
				this.#waiting.get(m.id)?.(m);
				return this.#waiting.delete(m.id);
		}
	}
	/** Asks Rogue Studio to do something. Resolves to `{ ok, error }`. */
	do(what) {
		if (this.status !== "ready" || !this.#ws) return Promise.resolve({
			ok: false,
			error: "Rogue Studio isn't connected."
		});
		const id = ++this.#seq;
		return new Promise((ok) => {
			const t = setTimeout(() => {
				this.#waiting.delete(id);
				ok({
					ok: false,
					error: "Rogue Studio didn't answer."
				});
			}, 15e3);
			this.#waiting.set(id, (m) => {
				clearTimeout(t);
				ok(m);
			});
			this.#ws.send(JSON.stringify({
				type: "do",
				id,
				do: what
			}));
		});
	}
};
// streamdeck/src/press.js
var want = (mode, now) => mode === "on" ? true : mode === "off" ? false : !now;
/** Keys where holding means something of its own. */
function hasHold(kind, s, st) {
	if (kind === "golive") return !!st?.live && s.confirmEnd !== "no";
	if (kind === "variable") return s.op !== "show" && (s.holdValue ?? "") !== "";
	return false;
}
/** `held`: the key was held; `multi`: part of a multi action (no holding there). */
function request(kind, s, st, { held = false, multi = false } = {}) {
	switch (kind) {
		case "golive": {
			const on = want(s.mode, st.live);
			if (on === st.live) return null;
			if (on) return { action: "goLive" };
			return held || multi || s.confirmEnd === "no" ? { action: "endStream" } : null;
		}
		case "record": {
			const on = want(s.mode, st.recording);
			return on === st.recording ? null : { action: on ? "startRecording" : "stopRecording" };
		}
		case "scene": return s.sceneId ? {
			action: "switchScene",
			sceneId: s.sceneId
		} : /* @__PURE__ */ new Error("Choose a scene.");
		case "workflow": return s.workflowId ? {
			action: "runWorkflow",
			workflowId: s.workflowId
		} : /* @__PURE__ */ new Error("Choose a workflow.");
		case "mute": {
			const src = st.sources.find((x) => x.ids.includes(s.sourceId));
			return src ? {
				action: "mute",
				ids: src.ids,
				muted: s.mode === "on" ? "on" : s.mode === "off" ? "off" : "toggle"
			} : /* @__PURE__ */ new Error("Choose a source.");
		}
		case "variable": {
			const name = s.name?.trim();
			if (!name) return /* @__PURE__ */ new Error("Choose a variable.");
			if (s.op === "show") return null;
			if (held) return {
				action: "setVariable",
				name,
				op: "set",
				value: String(s.holdValue)
			};
			return {
				action: "setVariable",
				name,
				op: s.op === "set" ? "set" : "add",
				value: String(s.value ?? "") === "" ? "1" : String(s.value)
			};
		}
		case "replay": return { action: "saveReplay" };
		default: return null;
	}
}
// streamdeck/src/plugin.js
var KINDS = [
	"golive",
	"record",
	"scene",
	"workflow",
	"mute",
	"variable",
	"replay",
	"heartrate"
];
var PREFIX = "app.roguestudio.desktop.";
/** Keys on screen: id → { action, kind, settings, shown }. */
var keys = /* @__PURE__ */ new Map();
var inspector = null;
var testPorts = process.env.ROGUE_STREAMDECK_PORTS?.split(",").map(Number);
var link = new Link({
	load: () => streamDeck.settings.getGlobalSettings(),
	save: (v) => streamDeck.settings.setGlobalSettings(v),
	log: (m) => streamDeck.logger.info(m),
	ports: testPorts,
	retryMs: testPorts ? 200 : void 0,
	onChange: () => {
		for (const id of keys.keys()) draw(id);
		sendOptions();
	}
});
function draw(id) {
	const k = keys.get(id);
	if (!k) return;
	const svg = face(k.kind, k.settings, link);
	if (svg === k.shown) return;
	k.shown = svg;
	k.action.setImage(`data:image/svg+xml,${encodeURIComponent(svg)}`).catch(() => {});
}
setInterval(() => {
	if (!link.state?.live && !link.state?.recording) return;
	for (const [id, k] of keys) if (k.kind === "golive" || k.kind === "record") draw(id);
}, 500);
/** The lists the key's settings choose from. */
function sendOptions() {
	if (!inspector) return;
	const st = link.state;
	const data = {
		event: "options",
		status: link.status,
		code: link.code,
		scenes: st?.scenes ?? [],
		workflows: st?.workflows ?? [],
		sources: (st?.sources ?? []).map((s) => ({
			id: s.ids[0],
			ids: s.ids,
			name: s.name
		})),
		vars: Object.keys(st?.vars ?? {})
	};
	streamDeck.ui.sendToPropertyInspector(data).catch(() => {});
}
async function send(action, kind, what, quiet) {
	if (what === null) return;
	const r = what instanceof Error ? {
		ok: false,
		error: what.message
	} : await link.do(what);
	if (!r.ok) {
		streamDeck.logger.warn(`${kind}: ${r.error}`);
		return action.showAlert();
	}
	if (!quiet) await action.showOk();
}
var Key = class extends SingletonAction {
	#holds = /* @__PURE__ */ new Map();
	constructor(kind) {
		super();
		this.kind = kind;
		this.manifestId = PREFIX + kind;
	}
	onWillAppear(ev) {
		if (!ev.action.isKey()) return;
		keys.set(ev.action.id, {
			action: ev.action,
			kind: this.kind,
			settings: ev.payload.settings,
			shown: null
		});
		draw(ev.action.id);
	}
	onWillDisappear(ev) {
		keys.delete(ev.action.id);
		clearTimeout(this.#holds.get(ev.action.id));
		this.#holds.delete(ev.action.id);
	}
	onDidReceiveSettings(ev) {
		const k = keys.get(ev.action.id);
		if (!k) return;
		k.settings = ev.payload.settings;
		draw(ev.action.id);
	}
	async onKeyDown(ev) {
		const { action, payload } = ev;
		if (link.status === "denied" || link.status === "closed") link.retry();
		if (link.status !== "ready") return link.status === "pairing" ? void 0 : action.showAlert();
		const s = payload.settings ?? {};
		const quiet = !["workflow", "replay"].includes(this.kind);
		if (payload.isInMultiAction) return send(action, this.kind, request(this.kind, s, link.state, { multi: true }), true);
		if (!hasHold(this.kind, s, link.state)) return send(action, this.kind, request(this.kind, s, link.state), quiet);
		this.#holds.set(action.id, setTimeout(() => {
			this.#holds.delete(action.id);
			if (link.state) send(action, this.kind, request(this.kind, s, link.state, { held: true }), false);
		}, 800));
	}
	onKeyUp(ev) {
		const t = this.#holds.get(ev.action.id);
		if (t === void 0) return;
		clearTimeout(t);
		this.#holds.delete(ev.action.id);
		if (link.state) return send(ev.action, this.kind, request(this.kind, ev.payload.settings ?? {}, link.state), true);
	}
	onPropertyInspectorDidAppear(ev) {
		inspector = ev.action.id;
		sendOptions();
	}
	onPropertyInspectorDidDisappear(ev) {
		if (inspector === ev.action.id) inspector = null;
	}
	onSendToPlugin(ev) {
		if (ev.payload?.event === "options") {
			inspector = ev.action.id;
			if (link.status === "denied") link.retry();
			sendOptions();
		}
	}
};
for (const kind of KINDS) streamDeck.actions.registerAction(new Key(kind));
await streamDeck.connect();
await link.start();
export {};
