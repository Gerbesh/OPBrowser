// Self-hosted Promise subset, executed by OPBrowser's own JS interpreter.
// The host-owned queueMicrotask supplies FIFO jobs and bounded checkpoints.
function Promise(executor) {
    var promise = this;
    promise._promiseBrand = true;
    promise._state = 0;
    promise._value = undefined;
    promise._first = null;
    promise._last = null;
    var alreadyResolved = false;

    promise._enqueue = function(reaction) {
        queueMicrotask(function() {
            try {
                var handler = reaction.rejected;
                if (promise._state === 1) handler = reaction.fulfilled;
                if (handler === undefined || handler === null) {
                    if (promise._state === 1) reaction.resolve(promise._value);
                    else reaction.reject(promise._value);
                } else {
                    reaction.resolve(handler(promise._value));
                }
            } catch (error) {
                reaction.reject(error);
            }
        });
    };

    promise._settle = function(state, value) {
        if (promise._state !== 0) return;
        promise._state = state;
        promise._value = value;
        var current = promise._first;
        promise._first = null;
        promise._last = null;
        while (current !== null) {
            var next = current.next;
            promise._enqueue(current);
            current = next;
        }
    };

    function reject(reason) {
        promise._settle(2, reason);
    }
    function adopt(value) {
        if (promise._state !== 0) return;
        if (value === promise) {
            reject(new TypeError("Promise cannot resolve to itself"));
            return;
        }
        if (value !== null && value !== undefined) {
            try {
                var then = value.then;
                if (then !== undefined && then !== null) {
                    var called = false;
                    value.then(function(next) {
                        if (!called) {
                            called = true;
                            adopt(next);
                        }
                    }, function(reason) {
                        if (!called) {
                            called = true;
                            reject(reason);
                        }
                    });
                    return;
                }
            } catch (error) {
                reject(error);
                return;
            }
        }
        promise._settle(1, value);
    }
    function resolve(value) {
        if (alreadyResolved) return;
        alreadyResolved = true;
        adopt(value);
    }
    function rejectOnce(reason) {
        if (alreadyResolved) return;
        alreadyResolved = true;
        reject(reason);
    }
    if (executor === undefined || executor === null) {
        throw new TypeError("Promise executor must be callable");
    }
    try {
        executor(resolve, rejectOnce);
    } catch (error) {
        rejectOnce(error);
    }
}

Promise.prototype.then = function(onFulfilled, onRejected) {
    var parent = this;
    return new Promise(function(resolve, reject) {
        var reaction = {
            fulfilled: onFulfilled,
            rejected: onRejected,
            resolve: resolve,
            reject: reject,
            next: null
        };
        if (parent._state === 0) {
            if (parent._last === null) parent._first = reaction;
            else parent._last.next = reaction;
            parent._last = reaction;
        } else {
            parent._enqueue(reaction);
        }
    });
};
Promise.prototype.catch = function(onRejected) {
    return this.then(undefined, onRejected);
};
Promise.prototype.finally = function(onFinally) {
    if (onFinally === undefined || onFinally === null) return this.then();
    return this.then(
        function(value) {
            return Promise.resolve(onFinally()).then(function() { return value; });
        },
        function(reason) {
            return Promise.resolve(onFinally()).then(function() { throw reason; });
        }
    );
};
Promise.resolve = function(value) {
    if (value !== null && value !== undefined && value._promiseBrand === true) return value;
    return new Promise(function(resolve) { resolve(value); });
};
Promise.reject = function(reason) {
    return new Promise(function(resolve, reject) { reject(reason); });
};

// Arrays and array-like hosts without a Symbol.iterator still use this path.
function _opPromiseLength(values) {
    if (values === null || values === undefined ||
        values.length === undefined || values.length === null) {
        throw new TypeError("Promise combinator requires an array-like value");
    }
    var count = values.length;
    if (count < 0 || count > 256 || count % 1 !== 0) {
        throw new TypeError("Promise combinator array length exceeds budget");
    }
    return count;
}

// Capture the intrinsic call so neither a custom resolve nor an iterator can
// change its receiver by supplying a shadowing .call property.
(function(call, iteratorKey, lengthOf, TypeError) {
    function combine(C, values, all) {
        var resolve, reject;
        var promise = new C(function(done, fail) {
            if (resolve !== undefined || reject !== undefined) {
                throw new TypeError("Promise capability executor already called");
            }
            resolve = done;
            reject = fail;
        });
        // Invalid capabilities throw synchronously, before resolve or the
        // iterator is read. Errors after this point reject the new promise.
        if (typeof resolve !== "function" || typeof reject !== "function") {
            throw new TypeError("Promise capability must provide resolve and reject");
        }
        var result = [], remaining = 1;
        function collect(index) {
            var called = false;
            return function(value) {
                if (called) return;
                called = true;
                result[index] = value;
                remaining = remaining - 1;
                if (remaining === 0) resolve(result);
            };
        }
        var iterator, close = false;
        try {
            var toPromise = C.resolve;
            if (typeof toPromise !== "function") {
                throw new TypeError("Promise constructor resolve must be callable");
            }
            var method = values[iteratorKey], next, count;
            if (method === undefined) {
                count = lengthOf(values);
            } else {
                iterator = call(method, values);
                next = iterator.next;
            }
            var index = 0, value, step;
            while (true) {
                close = false;
                if (method === undefined) {
                    if (index >= count) break;
                    value = values[index];
                } else {
                    step = call(next, iterator);
                    if (step === null || (typeof step !== "object" && typeof step !== "function")) {
                        throw new TypeError("Iterator result must be an object");
                    }
                    if (step.done) break;
                    value = step.value;
                    close = true;
                }
                if (index >= 256) throw new TypeError("Promise combinator input exceeds budget");
                var current = call(toPromise, C, value);
                if (all) {
                    remaining = remaining + 1;
                    current.then(collect(index), reject);
                } else {
                    current.then(resolve, reject);
                }
                index = index + 1;
            }
            // The extra count keeps synchronously settling thenables from
            // completing all() before the iterator reaches its end.
            if (all) {
                remaining = remaining - 1;
                if (remaining === 0) resolve(result);
            }
        } catch (error) {
            if (close) {
                try {
                    var finish = iterator.return;
                    if (typeof finish === "function") call(finish, iterator);
                } catch (ignored) {
                    // The original abrupt completion takes precedence.
                }
            }
            reject(error);
        }
        return promise;
    }
    Promise.all = function all(values) {
        "use strict";
        return combine(this, values, true);
    };
    Promise.race = function race(values) {
        "use strict";
        return combine(this, values, false);
    };
})(Function.prototype.call.bind(Function.prototype.call), Symbol.iterator, _opPromiseLength, TypeError);
Promise.allSettled = function allSettled(values) {
    return new Promise(function(resolve, reject) {
        try {
            var count = _opPromiseLength(values);
            var result = [];
            var remaining = count;
            if (count === 0) { resolve(result); return; }
            var i = 0;
            while (i < count) {
                (function(index) {
                    Promise.resolve(values[index]).then(
                        function(value) {
                            result[index] = {status: "fulfilled", value: value};
                            remaining = remaining - 1;
                            if (remaining === 0) resolve(result);
                        },
                        function(error) {
                            result[index] = {status: "rejected", reason: error};
                            remaining = remaining - 1;
                            if (remaining === 0) resolve(result);
                        }
                    );
                })(i);
                i = i + 1;
            }
        } catch (error) { reject(error); }
    });
};
Promise.any = function(values) {
    return new Promise(function(resolve, reject) {
        try {
            var count = _opPromiseLength(values);
            var errors = [];
            var remaining = count;
            function allRejected() {
                var error = new Error("All promises were rejected");
                error.name = "AggregateError";
                error.errors = errors;
                reject(error);
            }
            if (count === 0) { allRejected(); return; }
            var i = 0;
            while (i < count) {
                (function(index) {
                    Promise.resolve(values[index]).then(resolve, function(error) {
                        errors[index] = error;
                        remaining = remaining - 1;
                        if (remaining === 0) allRejected();
                    });
                })(i);
                i = i + 1;
            }
        } catch (error) { reject(error); }
    });
};
