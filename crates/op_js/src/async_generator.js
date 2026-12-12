// Async generators use the same resumable frames as synchronous iterators.
// A request can suspend on more than one await before it yields a value.
(function(P, key) {
    return function(frame, outer) {
        var tail;
        function step(op, input) {
            var result;
            try {
                result = frame[op](input);
            } catch (reason) {
                return P.reject(reason);
            }
            return P.resolve(result.value).then(function(value) {
                if (result.awaiting) return step("next", value);
                if (outer === undefined) return value;
                return { value: value, done: result.done };
            }, function(reason) {
                return step("throw", reason);
            });
        }
        function enqueue(op, input) {
            function resume() { return step(op, input); }
            var p = tail === undefined ? resume() : tail.then(resume, resume);
            tail = p;
            return p;
        }
        // Ordinary async functions containing suspension instructions start
        // immediately and expose only a single completion promise.
        if (outer === undefined) return step("next");
        outer.next = function(value) { return enqueue("next", value); };
        outer.return = function(value) { return enqueue("return", value); };
        outer.throw = function(value) { return enqueue("throw", value); };
        outer[key] = function() { return this; };
        return outer;
    };
})(Promise, Symbol.asyncIterator)
